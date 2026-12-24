-- Compatibility layer for wltk's optional Quick Deals mod (Steam 2460661464).
-- The native INSPECT/EQUALIZE path stays with Firaxis AI. CIVVIS seats are
-- engine humans: build their quotes locally and treat them as real offers that
-- enact immediately on Accept (via CivvisQuickDealsEnact.lua), while keeping
-- the leader portrait's Deal Details path available. Never send speculative
-- diplomacy to a human seat.
local cfg = CivvisControlConfig or {};
local contexts = { qd_offerautomator = true, qd_popuptab_sale = true, qd_popuptab_purchase = true };
local context = string.lower(ContextPtr:GetID() or "");
if not contexts[context] then return; end
include(context .. ".lua");
include("CivvisQuickDealsTerms");

local function read(fn, default)
	local ok, value = pcall(fn);
	if ok and value ~= nil then return value; end
	return default;
end

local function listed(list, id)
	for _, seat in ipairs(list or {}) do
		if tonumber(seat) == id then return true; end
	end
	return false;
end

local function active(pid)
	return cfg.Hotseat == true and GameConfiguration.IsHotseat()
		and pid == Game.GetLocalPlayer() and listed(cfg.HotseatHumanSeats, pid)
		and not listed(cfg.HotseatStubSeats, pid)
		and (not cfg.RequireHarness or read(function()
			return ExposedMembers.CivvisQuickDealsLive(cfg.HarnessRun);
		end, false));
end

local function civvis(pid)
	if not listed(cfg.HotseatSeats, pid) then return false; end
	-- In mixed games (`--front-seats` or a row switched back to AI), a Firaxis AI
	-- seat in `HotseatSeats` is not an engine human and stays on the native AI path.
	local player = Players ~= nil and Players[pid] or nil;
	if player ~= nil and type(player.IsHuman) == "function" then
		local ok, human = pcall(function() return player:IsHuman(); end);
		if ok and human == false then return false; end
	end
	return true;
end

local function eligible(pid, other)
	local player = Players[other];
	local dip = Players[pid]:GetDiplomacy();
	return other ~= pid and player ~= nil and player:IsAlive() and player:IsMajor()
		and dip:HasMet(other) and not dip:IsAtWarWith(other);
end

local function freePair(pid, other)
	return not DealManager.HasPendingDeal(pid, other) and not DealManager.HasPendingDeal(other, pid)
		and DiplomacyManager.FindOpenSessionID(pid, other) == nil;
end

local function favorPrice(deal, pid, other)
	return CivvisQuickDealsTerms.favorPrice(deal, pid, other);
end

local function canEnact()
	return read(function() return ExposedMembers.CivvisQuickDealsAcceptReady; end, nil) == cfg.RunTag
		and type(read(function() return ExposedMembers.CivvisQuickDealsEnact; end, nil)) == "function";
end

local function outgoing(pid, other)
	return DealManager.GetWorkingDeal(DealDirection.OUTGOING, pid, other);
end

local function valid(deal)
	deal:Validate();
	return deal:IsValid();
end

-- Market anchors are fallback estimates in Gold across the contract, not
-- claims about the DLL. When Firaxis returns comparable quotes, blend toward
-- their median. Keep a spread and cap the influence of extreme quotes.
local function profile(items, early)
	local base, favor, parts = 0, 0, {};
	for _, item in ipairs(items) do
		local kind, id, amount = item.Type, item.Id, item.Amount;
		if kind == DealItemTypes.FAVOR then
			favor = favor + amount;
			base = base + amount * (early and 2 or 5.5);
			parts[#parts + 1] = "favor";
		elseif kind == DealItemTypes.RESOURCES then
			local row = GameInfo.Resources[id];
			if not row then return nil; end
			if row.ResourceClassType == "RESOURCECLASS_LUXURY" then
				base = base + amount * 55;
			elseif row.ResourceClassType == "RESOURCECLASS_STRATEGIC" then
				base = base + amount * 3;
			else
				return nil;
			end
			parts[#parts + 1] = "resource:" .. tostring(id) .. ":" .. tostring(amount);
		elseif kind == DealItemTypes.GREATWORK then
			local work = GameInfo.GreatWorks[item.DescId];
			if not work then return nil; end
			base = base + 150;
			parts[#parts + 1] = "work:" .. work.GreatWorkObjectType;
		elseif kind == DealItemTypes.AGREEMENTS and id == DealAgreementTypes.OPEN_BORDERS then
			base = base + 25;
			parts[#parts + 1] = "borders";
		else
			return nil;
		end
	end
	if base <= 0 then return nil; end
	table.sort(parts);
	return base, table.concat(parts, ";"), favor;
end

local function quotePrice(items, native, asking, early)
	local base, key, favor = profile(items, early);
	if base == nil then return nil; end
	local prices = {};
	for _, offer in ipairs(native) do
		local comparable, otherKey, otherFavor = profile(offer.OfferedItems or {}, early);
		if key == otherKey and not offer.HasNonGoldItem and offer.Equalized ~= false
				and offer.Total > 0 and (key == "favor" or favor == otherFavor) then
			prices[#prices + 1] = key == "favor" and offer.Total * favor / otherFavor or offer.Total;
		end
	end
	if #prices > 0 then
		table.sort(prices);
		local median = (prices[math.floor((#prices + 1) / 2)] + prices[math.floor((#prices + 2) / 2)]) / 2;
		median = math.max(base * 0.5, math.min(base * 2, median));
		base = base * 0.35 + median * 0.65;
	end
	return math.max(favor, math.floor(base * (asking and 1.05 or 0.95) + 0.5));
end

-- Fill from lump Gold first, then installments. Never clip a quote to all the
-- payer has: an insolvent payer simply doesn't have an offer at that price.
local function addGold(deal, payer, price, reserve)
	local function add(duration)
		local item = deal:AddItemOfType(DealItemTypes.GOLD, payer);
		if item ~= nil then item:SetDuration(duration); end
		return item;
	end
	local lump = add(0);
	local paid = 0;
	if lump ~= nil then
		local cap = math.floor(lump:GetMaxAmount());
		if reserve then cap = math.max(0, cap - math.min(40, math.ceil(cap * 0.30))); end
		paid = math.min(cap, price);
		if paid > 0 then lump:SetAmount(paid); else deal:RemoveItemByID(lump:GetID()); end
	end
	local rest = price - paid;
	if rest <= 0 then return true; end
	local gpt = add(30);
	if gpt == nil then return false; end
	local amount = reserve and math.floor(rest / 30) or math.ceil(rest / 30);
	-- A CIVVIS bid may round down by a few Gold but cannot vanish or
	-- drop below the chosen price by a full installment.
	if amount <= 0 then
		deal:RemoveItemByID(gpt:GetID());
		return reserve and paid >= price * 0.9;
	end
	if amount > math.floor(gpt:GetMaxAmount()) then return false; end
	gpt:SetAmount(amount);
	return true;
end

local function key(deal)
	return read(function() return CivvisQuickDealsTerms.key(deal); end, nil);
end

if context == "qd_offerautomator" then
	if type(EndAIOfferFetch) ~= "function" or type(OnStartAIOfferFetch) ~= "function"
			or type(GetPlayerOfferInDeal) ~= "function" or type(HasJobRunning) ~= "function"
			or type(GetPlayerOfferedItemsInDeal) ~= "function" or type(AddAIOfferedItemsToDeal) ~= "function"
			or type(AddHumanOfferedItemsToDeal) ~= "function" then return; end
	ExposedMembers.CivvisQuickDealsReady = cfg.RunTag;
	local start, finish, nativeOffer = OnStartAIOfferFetch, EndAIOfferFetch, GetPlayerOfferInDeal;
	local fetch, drafts, pendingEnact = nil, {}, nil;
	local hasJob = HasJobRunning;
	HasJobRunning = function(...)
		return pendingEnact ~= nil or hasJob(...);
	end;
	local proceedPending = type(ProceedPendingJob) == "function" and ProceedPendingJob or nil;
	local function finishEnact()
		local job = pendingEnact;
		if job == nil then return; end
		pendingEnact = nil;
		LuaEvents.QD_EndAIOfferAccept(job.offered);
		if proceedPending ~= nil and not HasJobRunning() then proceedPending(); end
	end
	local hasEnactedEvent = false;
	pcall(function()
		if Events ~= nil and Events.DiplomacyDealEnacted ~= nil then
			Events.DiplomacyDealEnacted.Add(function(p1, p2)
				local job = pendingEnact;
				if job ~= nil and ((p1 == job.pid and p2 == job.other)
						or (p1 == job.other and p2 == job.pid)) then
					finishEnact();
				end
			end);
			hasEnactedEvent = true;
		end
	end);
	pcall(function()
		if Events ~= nil and Events.GameCoreEventPublishComplete ~= nil then
			Events.GameCoreEventPublishComplete.Add(function()
				local job = pendingEnact;
				if job == nil then return; end
				job.publishes = job.publishes + 1;
				if job.publishes >= 2 then finishEnact(); end
			end);
		end
	end);
	pcall(function()
		if LuaEvents.QDDealPopup_CloseRequest ~= nil then
			LuaEvents.QDDealPopup_CloseRequest.Add(function() pendingEnact = nil; end);
		end
		if LuaEvents.QD_OnSurpriseSession ~= nil then
			LuaEvents.QD_OnSurpriseSession.Add(function() pendingEnact = nil; end);
		end
	end);
	if type(OnStartAIOfferAccept) == "function" then
		ExposedMembers.CivvisQuickDealsAcceptReady = cfg.RunTag;
		local startAccept = OnStartAIOfferAccept;
		LuaEvents.QD_StartAIOfferAccept.Remove(startAccept);
		OnStartAIOfferAccept = function(pid, other, ...)
			if active(pid) and civvis(other) then
				local req = ExposedMembers.CivvisQuickDealsAccept;
				ExposedMembers.CivvisQuickDealsAccept = nil;
				if HasJobRunning() or not canEnact() then return; end
				local turn = Game.GetCurrentGameTurn();
				if type(req) ~= "table" or req.pid ~= pid or req.other ~= other
						or req.turn ~= turn or req.run ~= cfg.RunTag
						or type(req.key) ~= "string" then
					return;
				end
				if not eligible(pid, other) or not freePair(pid, other) then return; end
				local deal = outgoing(pid, other);
				if deal == nil or not favorPrice(deal, pid, other)
						or not valid(deal) or key(deal) ~= req.key then
					return;
				end
				local offered = GetPlayerOfferedItemsInDeal(deal, pid) or {};
				local pair = tostring(pid) .. ":" .. tostring(other);
				local prevDraft = drafts[pair];
				local reviews = type(ExposedMembers.CivvisQuickDealsReviews) == "table"
					and ExposedMembers.CivvisQuickDealsReviews or nil;
				local prevReview = reviews ~= nil and reviews[pair] or nil;
				drafts[pair] = nil;
				if reviews ~= nil then reviews[pair] = nil; end
				pendingEnact = { pid = pid, other = other, offered = offered, publishes = 0 };
				local ok, enacted = pcall(ExposedMembers.CivvisQuickDealsEnact, pid, other, req.key);
				if not (ok and enacted == true) then
					pendingEnact = nil;
					drafts[pair] = prevDraft;
					if reviews ~= nil then reviews[pair] = prevReview; end
					return;
				end
				req.enacted = true;
				if not hasEnactedEvent then finishEnact(); end
				return;
			end
			return startAccept(pid, other, ...);
		end;
		LuaEvents.QD_StartAIOfferAccept.Add(OnStartAIOfferAccept);
	end
	if type(OnStartMultiTurnGoldUpdate) == "function" then
		local startMtg = OnStartMultiTurnGoldUpdate;
		LuaEvents.QD_StartMultiTurnGoldUpdate.Remove(startMtg);
		OnStartMultiTurnGoldUpdate = function(pid, other, ...)
			if active(pid) and civvis(other) then return; end
			return startMtg(pid, other, ...);
		end;
		LuaEvents.QD_StartMultiTurnGoldUpdate.Add(OnStartMultiTurnGoldUpdate);
	end
	GetPlayerOfferInDeal = function(deal, pid, other, asking, ...)
		if active(pid) and deal ~= nil and not favorPrice(deal, pid, other) then return nil; end
		local offer = nativeOffer(deal, pid, other, asking, ...);
		if fetch and offer ~= nil and not civvis(other) then fetch.native[#fetch.native + 1] = offer; end
		return offer;
	end;
	LuaEvents.QD_StartAIOfferFetch.Remove(start);
	OnStartAIOfferFetch = function(pid, rivals, items, sellingType, subtype, ...)
		if HasJobRunning() or not active(pid) then return start(pid, rivals, items, sellingType, subtype, ...); end
		local native, ours = {}, {};
		for _, other in ipairs(rivals) do
			if civvis(other) then ours[#ours + 1] = other; else native[#native + 1] = other; end
		end
		fetch = { pid = pid, turn = Game.GetCurrentGameTurn(), asking = sellingType ~= nil,
			ours = ours, native = {} };
		ExposedMembers.CivvisQuickDealsRows = nil;
		return start(pid, native, items, sellingType, subtype, ...);
	end;
	LuaEvents.QD_StartAIOfferFetch.Add(OnStartAIOfferFetch);
	EndAIOfferFetch = function(...)
		local job = fetch;
		fetch = nil;
		if job and active(job.pid) and Game.GetCurrentGameTurn() == job.turn then
			local pid, rows = job.pid, {};
			local early = read(function() return Game.GetEras():GetCurrentEra(); end, 0) < 2;
			for _, other in ipairs(job.ours) do
				if eligible(pid, other) and freePair(pid, other) then
					local pair = tostring(pid) .. ":" .. tostring(other);
					local started = false;
					local row = read(function()
						local deal = outgoing(pid, other);
						if deal == nil then return nil; end
						if deal:GetItemCount() ~= 0 then
							-- Replace only our unedited draft. Never discard a
							-- person's unfinished draft or a pending proposal.
							if drafts[pair] == nil or drafts[pair] ~= key(deal) then return nil; end
							DealManager.ClearWorkingDeal(DealDirection.OUTGOING, pid, other);
							deal = outgoing(pid, other);
						end
						drafts[pair], started = nil, true;
						-- These helpers read the current fetch's requested items and
						-- apply Quick Deals' normal deal availability/filters.
						if job.asking then AddAIOfferedItemsToDeal(deal, other);
						else AddHumanOfferedItemsToDeal(deal, other); end
						local owner = job.asking and other or pid;
						local payer = job.asking and pid or other;
						local items = GetPlayerOfferedItemsInDeal(deal, owner);
						local price = quotePrice(items, job.native, job.asking, early);
						if price and addGold(deal, payer, price, not job.asking)
								and valid(deal) and favorPrice(deal, pid, other) then
							local offer = nativeOffer(deal, pid, other, job.asking);
							local fingerprint = key(deal);
							if offer and fingerprint then
								offer.Civvis, offer.Equalized = true, true;
								return { offer = offer, key = fingerprint };
							end
						end
					end, nil);
					if row then
						drafts[pair] = row.key;
						rows[#rows + 1] = row;
					elseif started then
						DealManager.ClearWorkingDeal(DealDirection.OUTGOING, pid, other);
					end
				end
			end
			ExposedMembers.CivvisQuickDealsRows = { pid = pid, turn = job.turn, rows = rows };
		end
		return finish(...);
	end;
	return;
end

if type(GetAIPlayersToCheck) ~= "function" or type(OnEndAIOfferFetch) ~= "function"
		or type(PopulateAIOffer) ~= "function" or type(OnShowDealDetails) ~= "function"
		or type(OnAcceptDeal) ~= "function" then return; end
local getPlayers, endFetch, populate = GetAIPlayersToCheck, OnEndAIOfferFetch, PopulateAIOffer;
local showDetails, acceptDeal = OnShowDealDetails, OnAcceptDeal;
local reviewable = {};
GetAIPlayersToCheck = function(player, ...)
	local rivals = getPlayers(player, ...);
	local pid = player:GetID();
	if active(pid) and ExposedMembers.CivvisQuickDealsReady == cfg.RunTag then
		local seen = {};
		for _, id in ipairs(rivals) do seen[id] = true; end
		for _, id in ipairs(cfg.HotseatSeats or {}) do
			id = tonumber(id);
			if id ~= nil and not seen[id] and civvis(id) and eligible(pid, id) then
				rivals[#rivals + 1], seen[id] = id, true;
			end
		end
	end
	return rivals;
end;

LuaEvents.QD_EndAIOfferFetch.Remove(endFetch);
OnEndAIOfferFetch = function(offers, ...)
	local pid, turn = Game.GetLocalPlayer(), Game.GetCurrentGameTurn();
	reviewable = {};
	local book = ExposedMembers.CivvisQuickDealsRows;
	if active(pid) and not ContextPtr:IsHidden() and book and book.pid == pid and book.turn == turn then
		-- Copy: other tabs are also listeners on the same event.
		local both = {};
		for _, offer in ipairs(offers) do both[#both + 1] = offer; end
		for _, row in ipairs(book.rows) do
			reviewable[row.offer.PlayerId] = { key = row.key, turn = turn };
			both[#both + 1] = row.offer;
		end
		offers = both;
	end
	return endFetch(offers, ...);
end;
LuaEvents.QD_EndAIOfferFetch.Add(OnEndAIOfferFetch);

OnShowDealDetails = function(other, ...)
	local pid, turn = Game.GetLocalPlayer(), Game.GetCurrentGameTurn();
	if active(pid) then
		local deal = outgoing(pid, other);
		if deal == nil or not favorPrice(deal, pid, other) then return; end
		if civvis(other) then
			local row = reviewable[other];
			if row == nil or row.turn ~= turn or not eligible(pid, other) or not freePair(pid, other)
					or not valid(deal) or row.key ~= key(deal) then return; end
			local reviews = ExposedMembers.CivvisQuickDealsReviews or {};
			reviews[tostring(pid) .. ":" .. tostring(other)] = { key = row.key, turn = turn, run = cfg.HarnessRun or cfg.RunTag };
			ExposedMembers.CivvisQuickDealsReviews = reviews;
		end
	end
	return showDetails(other, ...);
end;

OnAcceptDeal = function(other, ...)
	local pid, turn = Game.GetLocalPlayer(), Game.GetCurrentGameTurn();
	if active(pid) then
		if civvis(other) then
			if not canEnact() then return OnShowDealDetails(other, ...); end
			local row = reviewable[other];
			local deal = outgoing(pid, other);
			if row == nil or row.turn ~= turn or not eligible(pid, other) or not freePair(pid, other)
					or deal == nil or not favorPrice(deal, pid, other)
					or not valid(deal) or row.key ~= key(deal) then
				return;
			end
			local req = { pid = pid, other = other, turn = turn, key = row.key, run = cfg.RunTag };
			ExposedMembers.CivvisQuickDealsAccept = req;
			LuaEvents.QD_StartAIOfferAccept(pid, other);
			if req.enacted and reviewable[other] == row then reviewable[other] = nil; end
			return;
		end
		local deal = outgoing(pid, other);
		if deal == nil or not favorPrice(deal, pid, other) then return; end
	end
	return acceptDeal(other, ...);
end;

PopulateAIOffer = function(offer, controls, ...)
	populate(offer, controls, ...);
	if offer.Civvis then
		if canEnact() then
			controls.DealDetails:SetHide(true);
			controls.AcceptDeal:SetHide(false);
			controls.AcceptDeal:RegisterCallback(Mouse.eLClick, function() OnAcceptDeal(offer.PlayerId); end);
		else
			controls.AcceptDeal:SetHide(true);
			controls.DealDetails:SetHide(false);
			controls.DealDetails:SetToolTipString("Review and propose this quote. CIVVIS answers on its turn.");
			controls.DealDetails:RegisterCallback(Mouse.eLClick, function() OnShowDealDetails(offer.PlayerId); end);
		end
		controls.IncreaseMTG:SetDisabled(true);
		controls.DecreaseMTG:SetDisabled(true);
		controls.OneTimeGold.SelectButton:SetDisabled(true);
		controls.MultiTurnGold.SelectButton:SetDisabled(true);
	end
end;
