-- Offline regression for the surplus-sale lane: the `sell` order arm and the
-- `Events.DiplomacyIncomingDeal` handler that closes what the rival offers.
--
-- The lane asks the rival's own valuation for the gold (EQUALIZE) and accepts
-- only an answer that returns exactly the offered items against gold at or
-- above the floor the order carried. This test loads the shipped agent and
-- exercises the real `applyOrder` arm and the real handler against a deal
-- manager fixture, so a regression to a blind PROPOSED, a session, or an
-- accept of a foreign counter-offer fails here rather than in a live game.
--
-- Run: lua5.1 tools/civ6_control/mod/deal_sale_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
setmetatable(_G, { __index = function(_, key)
	if key == "CivvisApplyOrder" or key == "CivvisOnIncomingDeal" or key == "CivvisTrade" then
		return rawget(_G, key);
	end
	return stub()
end })

-- The direct (session-less) path is what these cases pin; the session lane
-- has its own regression in `deal_session_test.lua`.
CivvisControlConfig = { TradeRetryTurns = 3, TradeResponseTurns = 2, DealSessions = false }

-- Capture the agent's ledger lines so the events the lane writes can be
-- asserted on, not just its return values.
local events = {}
local realPrint = print
print = function(line)
	if type(line) == "string" and (line:find('"kind":"deal_', 1, true) or line:find('"kind":"orders"', 1, true)) then
		events[#events + 1] = line
	end
end

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))

local applyOrder = rawget(_G, "CivvisApplyOrder")
assert(type(applyOrder) == "function", "CivvisControlAgent.lua did not export CivvisApplyOrder")
local onIncoming = rawget(_G, "CivvisOnIncomingDeal")
assert(type(onIncoming) == "function", "CivvisControlAgent.lua did not export CivvisOnIncomingDeal")
local trade = rawget(_G, "CivvisTrade")
assert(type(trade) == "table", "CivvisControlAgent.lua did not export CivvisTrade")
local tradeableLuxuries = rawget(_G, "CivvisTradeableLuxuries")
assert(type(tradeableLuxuries) == "function",
	"CivvisControlAgent.lua did not export CivvisTradeableLuxuries")

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		realPrint(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		realPrint(string.format("ok   %s = %s", name, tostring(got)))
	end
end

local function lastEvent(kind)
	for i = #events, 1, -1 do
		if events[i]:find('"kind":"' .. kind .. '"', 1, true) then return events[i] end
	end
	return nil
end

local function eventField(line, key)
	if line == nil then return nil end
	local quoted = line:match('"' .. key .. '":"([^"]*)"')
	if quoted ~= nil then return quoted end
	return line:match('"' .. key .. '":([^,}]*)')
end

DealDirection = { OUTGOING = "outgoing", INCOMING = "incoming" }
DealItemTypes = { RESOURCES = "resources", FAVOR = "favor", GOLD = "gold", AGREEMENTS = "agreements", GREATWORK = "greatwork", CAPTIVE = "captive" }
-- Real values, not the _G stub: the buy arm compares an incoming item's
-- subtype against `DealAgreementTypes.OPEN_BORDERS`, and the stub would hand
-- back a fresh table on every read so nothing could ever match.
DealAgreementTypes = { MAKE_PEACE = "make_peace", OPEN_BORDERS = "open_borders" }
DealProposalAction = {
	PENDING = "pending", PROPOSED = "proposed", ACCEPTED = "accepted", REJECTED = "rejected",
	ADJUSTED = "adjusted", EQUALIZE = "equalize", EQUALIZE_FAILED = "equalize_failed",
}
-- `ResourceClassType` is optional: the sale arm's sole-copy guard and the
-- luxury purchase both read it, and a row without one is not a luxury.
local resourceRows = {
	RESOURCE_DYES = { ResourceType = "RESOURCE_DYES", Index = 12 },
	RESOURCE_IRON = { ResourceType = "RESOURCE_IRON", Index = 44 },
	RESOURCE_SILK = { ResourceType = "RESOURCE_SILK", Index = 30 },
	RESOURCE_AMBER = { ResourceType = "RESOURCE_AMBER", Index = 3,
		ResourceClassType = "RESOURCECLASS_LUXURY" },
	RESOURCE_JADE = { ResourceType = "RESOURCE_JADE", Index = 18,
		ResourceClassType = "RESOURCECLASS_LUXURY" },
	RESOURCE_TRUFFLES = { ResourceType = "RESOURCE_TRUFFLES", Index = 31,
		ResourceClassType = "RESOURCECLASS_LUXURY" },
	RESOURCE_NITER = { ResourceType = "RESOURCE_NITER", Index = 46,
		ResourceClassType = "RESOURCECLASS_STRATEGIC" },
}
GameInfo = {
	Resources = setmetatable({}, { __index = function(_, key)
		if type(key) == "number" then
			for _, row in pairs(resourceRows) do
				if row.Index == key then return row end
			end
			return nil
		end
		return resourceRows[key]
	end }),
	Resource_Consumption = { RESOURCE_IRON = { Accumulate = true }, RESOURCE_NITER = { Accumulate = true } },
	-- Indexable by NAME (the sell arm's `want.name` lookup) and by the
	-- description id a possible-items entry carries (`ForTypeDescriptionID`),
	-- the way the shipped deal screen reads the same table both ways.
	GreatWorks = (function()
		local poe = { GreatWorkType = "GREATWORK_POE_1", Index = 61,
			GreatWorkObjectType = "GREATWORKOBJECT_WRITING" }
		local music = { GreatWorkType = "GREATWORK_MUSIC_1", Index = 62,
			GreatWorkObjectType = "GREATWORKOBJECT_MUSIC" }
		return { GREATWORK_POE_1 = poe, [61] = poe, [62] = music }
	end)(),
}
Game = {
	GetLocalPlayer = function() return 7 end,
	GetCurrentGameTurn = function() return 50 end,
}
DiplomacyManager = {
	FindOpenSessionID = function() return nil end,
	RequestSession = function() SESSION_OPENED = true end,
}

-- One fixture = one rival's deal manager. `opts.possible` lists what the
-- engine says we can trade (by resource name -> MaxAmount) and
-- `opts.theirPossible` what the RIVAL can (the owner argument decides which
-- list answers); `opts.own` is the host's own count of what we hold (by
-- resource name, default 0); `opts.incoming` is the rival's answer, a list
-- of {kind, from, duration, amount, valueType}.
local function fixture(opts)
	opts = opts or {}
	local state = { calls = {}, items = {} }
	local function call(name) state.calls[#state.calls + 1] = name end

	local nextId = 100
	local function newItem(kind)
		local item = { kind = kind, id = nextId }
		nextId = nextId + 1
		function item:SetValueType(v) self.valueType = v; call("value_type") end
		function item:SetSubType(v) self.subType = v; call("sub_type") end
		function item:GetSubType() return self.subType end
		function item:SetDuration(v) self.duration = v; call("duration") end
		function item:SetAmount(v) self.amount = v; call("amount") end
		function item:GetMaxAmount()
			if kind == DealItemTypes.FAVOR then return opts.favorMax or 999 end
			return opts.resourceMax or 999
		end
		function item:IsValid() return opts.itemValid ~= false end
		function item:GetID() return self.id end
		return item
	end

	local outgoing = {}
	function outgoing:GetItemCount() return #state.items end
	function outgoing:AddItemOfType(kind, owner)
		call("add_" .. tostring(kind))
		local item = newItem(kind)
		item.owner = owner
		state.items[#state.items + 1] = item
		return item
	end
	function outgoing:Validate() state.validated = true; call("validate") end
	function outgoing:IsValid() call("valid"); return opts.dealValid ~= false end
	function outgoing:RemoveItemByID(id)
		state.removed = state.removed or {}
		state.removed[#state.removed + 1] = id
		call("remove")
	end

	local incoming = {}
	function incoming:Items()
		local list = opts.incoming or {}
		local i = 0
		return function()
			i = i + 1
			local spec = list[i]
			if spec == nil then return nil end
			return {
				GetType = function() return spec.kind end,
				GetFromPlayerID = function() return spec.from end,
				GetDuration = function()
					if spec.unreadable then error("item no longer available") end
					if spec.unknownDuration then return nil end
					return spec.duration or 0
				end,
				GetAmount = function() return spec.amount or 0 end,
				GetValueType = function() return spec.valueType end,
				GetSubType = function() return spec.subType end,
			}
		end
	end

	DealManager = {
		HasPendingDeal = function(pid, subject)
			state.pendingArgs = { pid, subject }
			call("pending")
			return opts.hostPending or false
		end,
		ClearWorkingDeal = function(direction, pid, subject)
			state.clearArgs = { direction, pid, subject }
			state.clears = (state.clears or 0) + 1
			call("clear")
		end,
		GetWorkingDeal = function(direction, pid, subject)
			state.dealArgs = { direction, pid, subject }
			call("working_" .. tostring(direction))
			if opts.noWorkingDeal then return nil end
			if direction == DealDirection.INCOMING then return incoming end
			return outgoing
		end,
		GetPossibleDealItems = function(owner, other, kind, deal)
			call("possible")
			state.possibleArgs = { owner, other }
			if kind == DealItemTypes.AGREEMENTS then return opts.agreements or {} end
			local out = {}
			if kind == DealItemTypes.GREATWORK then
				-- `opts.possibleWorks` is a list of {ForType = instance,
				-- ForTypeDescriptionID = GameInfo.GreatWorks index}.
				for _, entry in ipairs(opts.possibleWorks or {}) do
					out[#out + 1] = { ForType = entry.ForType,
						ForTypeDescriptionID = entry.ForTypeDescriptionID,
						IsValid = entry.IsValid ~= false }
				end
				return out
			end
			if kind == DealItemTypes.CAPTIVE then
				-- `opts.captives`: the ForType of each of our Spies the
				-- rival (the owner) holds; `opts.captiveInvalid` marks one
				-- the host would not let go.
				if owner == 7 then return out end
				if opts.captivesNil then return nil end
				for _, forType in ipairs(opts.captives or {}) do
					out[#out + 1] = { ForType = forType,
						IsValid = opts.captiveInvalid ~= forType }
				end
				return out
			end
			local list = owner == 7 and (opts.possible or {}) or (opts.theirPossible or {})
			for name, max in pairs(list) do
				out[#out + 1] = { ForType = resourceRows[name].Index, MaxAmount = max, IsValid = true }
			end
			return out
		end,
		SendWorkingDeal = function(action, pid, subject)
			state.sends = state.sends or {}
			state.sends[#state.sends + 1] = { action, pid, subject }
			call("send_" .. tostring(action))
			-- An engine that answers from inside the ask, before it returns.
			if action == DealProposalAction.EQUALIZE and opts.answerInline ~= nil then
				opts.incoming = opts.answerInline
				onIncoming(subject, pid, DealProposalAction.ADJUSTED)
			end
		end,
		CopyIncomingToOutgoingWorkingDeal = function(pid, subject)
			state.copied = { pid, subject }
			call("copy")
		end,
		AreWorkingDealsEqual = function(pid, subject)
			call("equal")
			return opts.dealsEqual ~= false
		end,
	}
	Players = setmetatable({}, {
		__index = function()
			return {
				IsMajor = function() return opts.major ~= false end,
				IsHuman = opts.agreements and function() return opts.person == true end,
				GetDiplomacy = function()
					return { HasOpenBordersFrom = function(_, from)
						assert(from == 7)
						return opts.granted == true
					end }
				end,
			}
		end,
	})
	local player = {
		GetDiplomacy = function()
			return {
				HasMet = function(_, subject) return opts.met ~= false end,
				IsAtWarWith = function(_, subject) return opts.atWar == true end,
				HasOpenBordersFrom = function(_, subject) return opts.alreadyOpen == true end,
			}
		end,
		GetResources = function()
			return { GetResourceAmount = function(_, index)
				for name, row in pairs(resourceRows) do
					if row.Index == index then return (opts.own or {})[name] or 0 end
				end
				return 0
			end }
		end,
	}
	return state, player
end

local function callAt(state, wanted)
	for index, name in ipairs(state.calls) do
		if name == wanted then return index end
	end
	return nil
end

local function itemOfKind(state, kind)
	for _, item in ipairs(state.items) do
		if item.kind == kind then return item end
	end
	return nil
end

-- The exporter and the buy planner must see the same useful catalogue: the
-- rival's side of the host deal, minus luxuries the seat already owns. This
-- is the exact live failure guard; choosing by rival Gold alone sent a
-- `buy_no_luxury` ask to the richest rival even though another rival could
-- sell a copy.
local catalogue, cataloguePlayer = fixture({
	theirPossible = { RESOURCE_AMBER = 1, RESOURCE_JADE = 1 },
	own = { RESOURCE_AMBER = 1 },
})
local candidates = tradeableLuxuries(cataloguePlayer, 7, 3)
check("the stock probe asks the rival side", catalogue.possibleArgs[1] .. ":" .. catalogue.possibleArgs[2], "3:7")
check("the stock probe skips an owned luxury", candidates[1], "RESOURCE_JADE")
check("the stock probe returns only useful luxuries", #candidates, 1)

local emptyCatalogue, emptyCataloguePlayer = fixture({ theirPossible = { RESOURCE_IRON = 5 } })
local noCandidates = tradeableLuxuries(emptyCataloguePlayer, 7, 3)
check("the stock probe distinguishes no luxury from an error", #noCandidates, 0)

do
	-- Exercise the exported value, including the direction of the query.
	local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
	local source = file:read("*a"); file:close()
	local expression = assert(source:match("our_tradeable_resources = (try%(function%(%).-end, nil%)),"))
	local export = assert(loadstring("return " .. expression))
	local state, player = fixture({
		possible = { RESOURCE_NITER = 3, RESOURCE_AMBER = 1 },
		theirPossible = { RESOURCE_JADE = 2 },
	})
	local env = setmetatable({
		player = player, pid = 7, otherId = 3, turn = 93, theirLuxuries = { "RESOURCE_JADE" },
		try = function(fn, fallback)
			local ok, value = pcall(fn)
			if ok then return value end
			return fallback
		end,
	}, { __index = _G })
	setfenv(export, env)
	env.cfg = { Hotseat = false }
	check("ordinary turns skip the payment read", export(), nil)
	env.turn = 94
	env.theirLuxuries = {}
	check("no luxury to buy skips the payment read", export(), nil)
	check("skipped reads leave the deal untouched", state.possibleArgs, nil)
	-- A Hot Seat proposal can be made outside the market turns.
	env.cfg.Hotseat, env.turn, env.frame = true, 93, 0
	local partner = "ai"
	env.CivvisTrade = { seatKind = function(id) assert(id == 3); return partner end }
	check("AI on an ordinary Hot Seat turn needs no proposal read", export(), nil)
	env.turn = 96
	check("turn 0 of the week shows an AI our spares", assert(export()).RESOURCE_AMBER, 1)
	env.frame = 1
	check("a replan on it does not", export(), nil)
	env.turn, env.frame = 93, 0
	for _, kind in ipairs({ "civvis", "person" }) do
		partner, env.frame = kind, 1
		check("a replan needs no proposal read", export(), nil)
		env.frame = 0
		local offers = assert(export(), "expected the Hot Seat offer column")
		check("Hot Seat proposal reads our side", table.concat(state.possibleArgs, ":"), "7:3")
		check("Hot Seat reads our actual limit", offers.RESOURCE_NITER, 3)
		check("Hot Seat does not add the other side's items", offers.RESOURCE_JADE, nil)
	end
	-- The proposal code can trust a missing luxury only when the working
	-- deal is empty and the read did not hide a promise or lose a quote.
	partner = "civvis"
	local function readMenu()
		env.completeLuxuryMenu = nil
		local offers = export()
		return env.completeLuxuryMenu == true, offers
	end
	check("empty outgoing deal, full seller menu", readMenu(), true)
	local current = DealManager.GetWorkingDeal(DealDirection.OUTGOING, 7, 3)
	local count = current.GetItemCount
	current.GetItemCount = function() return 1 end
	check("working offer can tie up a copy", readMenu(), false)
	current.GetItemCount = function() error("no deal count") end
	local complete, offered = readMenu()
	check("missing count keeps the old menu", offered.RESOURCE_AMBER, 1)
	check("missing count leaves absence unknown", complete, false)
	current.GetItemCount = count
	local old = trade.pending
	local key = "RESOURCES:" .. resourceRows.RESOURCE_AMBER.Index
	trade.pending = { [4] = { gave = { [key] = 1 } } }
	complete, offered = readMenu()
	check("promised Amber is still hidden", offered.RESOURCE_AMBER, nil)
	check("hidden Amber is not evidence against the sale", complete, false)
	trade.pending = { [4] = { gave = { ["RESOURCES:931"] = 1 } } }
	check("a prior promise may already be off the list", readMenu(), false)
	trade.pending = old
	local query = DealManager.GetPossibleDealItems
	DealManager.GetPossibleDealItems = function()
		return { { ForType = resourceRows.RESOURCE_AMBER.Index, IsValid = true } }
	end
	check("a missing price leaves the menu incomplete", readMenu(), false)
	DealManager.GetPossibleDealItems = function() return nil end
	check("no list cannot disprove the sale", readMenu(), false)
	DealManager.GetPossibleDealItems = function() return {} end
	check("a successful empty read accounts for all luxuries", readMenu(), true)
	DealManager.GetPossibleDealItems = function()
		return { [2] = { ForType = resourceRows.RESOURCE_AMBER.Index, MaxAmount = 1 } }
	end
	check("an incomplete sequence leaves absence uncertain", readMenu(), false)
	DealManager.GetPossibleDealItems = query
	env.frame = 1
	check("a replan has no new seller menu", readMenu(), false)
	env.cfg.Hotseat, env.turn, env.frame = false, 94, 0
	env.theirLuxuries = { "RESOURCE_JADE" }
	local limits = assert(export())
	check("payment reads our side", table.concat(state.possibleArgs, ":"), "7:3")
	check("available luxury payment", limits.RESOURCE_AMBER, 1)
	check("available strategic payment", limits.RESOURCE_NITER, 3)
	trade.pending[4] = { gave = { ["RESOURCES:46"] = 1 } }
	local unpromised = assert(export())
	check("an outstanding offer ties up the resource", unpromised.RESOURCE_NITER, nil)
	check("unrelated payment remains available", unpromised.RESOURCE_AMBER, 1)
	trade.pending[4] = nil
	check("the seller's stock is separate", limits.RESOURCE_JADE, nil)
	check("read never adds to the deal", #state.items, 0)
	check("read never clears a working deal", state.clears, nil)
	check("read never sends a deal", state.sends, nil)
	DealManager.GetPossibleDealItems = function()
		return { { ForType = 46, MaxAmount = 5, IsValid = false }, { ForType = 3, MaxAmount = 0 } }
	end
	check("known empty payment column", next(export()), nil)
	DealManager.GetPossibleDealItems = function() error("API unavailable") end
	check("unreadable payment column is unknown", export(), nil)
end

do
	-- Read-only strategic offers, as shown in the rival's deal column.
	local tradeableStrategics = rawget(_G, "CivvisTradeableStrategics")
	assert(type(tradeableStrategics) == "function",
	    "CivvisControlAgent.lua did not export CivvisTradeableStrategics")
	resourceRows.RESOURCE_ALUMINUM = { ResourceType = "RESOURCE_ALUMINUM", Index = 45,
	    ResourceClassType = "RESOURCECLASS_STRATEGIC" }
	resourceRows.RESOURCE_IRON.ResourceClassType = "RESOURCECLASS_STRATEGIC"
	local strategicCatalogue, strategicPlayer = fixture({
	    theirPossible = { RESOURCE_ALUMINUM = 24, RESOURCE_IRON = 7, RESOURCE_AMBER = 1 },
	    own = { RESOURCE_ALUMINUM = 5 },
	})
	local strategics = tradeableStrategics(strategicPlayer, 7, 3)
	check("strategic catalogue reads their side", table.concat(strategicCatalogue.possibleArgs, ":"), "3:7")
	check("strategic catalogue preserves offered Aluminum", strategics.RESOURCE_ALUMINUM, 24)
	check("strategic catalogue preserves offered Iron", strategics.RESOURCE_IRON, 7)
	check("strategic catalogue excludes luxuries", strategics.RESOURCE_AMBER, nil)
	check("strategic catalogue never clears a working deal", strategicCatalogue.clears, nil)
	check("strategic catalogue never submits a deal", strategicCatalogue.sends, nil)
	check("strategic catalogue never adds a deal item", #strategicCatalogue.items, 0)
	local emptyStrategics, emptyStrategicPlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1 } })
	check("known absence is an empty strategic catalogue", next(tradeableStrategics(emptyStrategicPlayer, 7, 3)), nil)
	local missingDeal, missingDealPlayer = fixture({ noWorkingDeal = true })
	check("missing deal is unknown strategic stock", tradeableStrategics(missingDealPlayer, 7, 3), nil)
	for _, opts in ipairs({ { met = false }, { atWar = true }, { major = false } }) do
	    local unavailable, unavailablePlayer = fixture(opts)
	    check("unavailable partner has unknown strategic stock", tradeableStrategics(unavailablePlayer, 7, 3), nil)
	    check("unavailable partner is not queried", unavailable.possibleArgs, nil)
	end
	local malformed, malformedPlayer = fixture({})
	DealManager.GetPossibleDealItems = function()
	    return {
	        { ForType = 45, MaxAmount = 8, IsValid = false },
	        { ForType = 44, MaxAmount = -2 },
	        { ForType = 45, MaxAmount = 0 },
	        { ForType = 44, MaxAmount = 0/0 },
	        { ForType = 45, MaxAmount = math.huge },
	        { ForType = 44, MaxAmount = "7" },
	        { ForType = 999, MaxAmount = 7 },
	    }
	end
	check("malformed offers do not become strategic stock", next(tradeableStrategics(malformedPlayer, 7, 3)), nil)
	DealManager.GetPossibleDealItems = function() return nil end
	check("missing catalogue is unknown strategic stock", tradeableStrategics(malformedPlayer, 7, 3), nil)

	-- Execute the actual exporter expression too: the helper must be wired in,
	-- and a host API failure must omit the field instead of exporting zero stock.
	local catalogueSource = assert(io.open(here .. "/CivvisControlAgent.lua"))
	local catalogueText = catalogueSource:read("*a"); catalogueSource:close()
	local catalogueExpression = assert(catalogueText:match(
	    "tradeable_strategics = (try%(function%(%).-end, nil%)),"))
	local _, exportPlayer = fixture({ theirPossible = { RESOURCE_ALUMINUM = 24 } })
	local exportCatalogue = assert(loadstring("return " .. catalogueExpression))
	setfenv(exportCatalogue, setmetatable({
	    -- No column read beforehand: the helper asks for it itself.
	    player = exportPlayer, pid = 7, otherId = 3, theirGoods = false,
	    CivvisTradeableStrategics = tradeableStrategics,
	    try = function(fn, fallback)
	        local success, value = pcall(fn)
	        if success then return value end
	        return fallback
	    end,
	}, { __index = _G }))
	check("rival state exports the strategic catalogue", exportCatalogue().RESOURCE_ALUMINUM, 24)
	DealManager.GetPossibleDealItems = function() error("API unavailable") end
	check("failed strategic export stays unknown", exportCatalogue(), nil)

end

local function sellOrder(pid, subject, player, turn, verb, floor)
	return applyOrder(player, pid, {
		kind = "sell", subject = tostring(subject), verb = verb, x = floor, y = 0,
	}, turn)
end

local function reset()
	for k in pairs(trade.pending) do trade.pending[k] = nil end
	for k in pairs(trade.asked) do trade.asked[k] = nil end
	SESSION_OPENED = nil
end

-- The grantor is our seat. A purchase from the other side is independent.
do
	local borders = DealAgreementTypes.OPEN_BORDERS
	local function ask(opts, verb, floor)
		reset()
		opts.agreements = opts.agreements or { { SubType = borders, Duration = 30, IsValid = true } }
		local quote, player = fixture(opts)
		local sent = sellOrder(7, 3, player, 50, verb or "OPEN_BORDERS", floor or 26)
		return sent, quote
	end
	for _, case in ipairs({
		{ { person = true } }, { { granted = true } }, { { agreements = {} } },
		{ { agreements = { { SubType = borders, Duration = 30, IsValid = false } } } },
		{ { agreements = { { SubType = borders } } } },
		{ { agreements = { { SubType = DealAgreementTypes.MAKE_PEACE, Duration = 30 } } } },
		{ { itemValid = false } }, { { dealValid = false } },
		{ {}, "OPEN_BORDERS,FAVOR=10" }, { {}, "OPEN_BORDERS", 0 },
	}) do
		local sent, quote = ask(unpack(case))
		check("unavailable or bundled passage refused", sent, false)
		check("nothing sent for a refused grant", quote.sends, nil)
		check("a refused grant has no pending answer", trade.pending[3], nil)
	end
	local function agreement(owner, duration, subtype)
		return { kind = DealItemTypes.AGREEMENTS, from = owner, subType = subtype or borders, duration = duration }
	end
	local function gold(amount, duration)
		return { kind = DealItemTypes.GOLD, from = 3, amount = amount, duration = duration }
	end
	local grant = agreement(7, 30)
	for _, case in ipairs({
		{ true, grant, gold(26) }, { true, grant, gold(1, 30), gold(1) },
		{ false, grant, gold(25) }, { false, grant, gold(2, 1) },
		{ false, grant, gold(26.5) },
		{ false, grant, { kind = DealItemTypes.GOLD, from = 3, amount = 80, unknownDuration = true } },
		{ false, grant, gold(80), { kind = DealItemTypes.FAVOR, from = 7, unreadable = true } },
		{ false, { kind = DealItemTypes.AGREEMENTS, from = 7, duration = 30 }, gold(80) },
		{ false, agreement(7, 31), gold(80) }, { false, agreement(1, 30), gold(80) },
		{ false, agreement(7, 30, DealAgreementTypes.MAKE_PEACE), gold(80) },
		{ false, grant, grant, gold(80) }, { false, grant, gold(80), agreement(3, 30) },
		{ false, grant, gold(80), { kind = DealItemTypes.FAVOR, from = 7, amount = 1 } },
	}) do
		local sent, quote = ask({ alreadyOpen = true })
		check("passage at the engine's price is asked", sent, true)
		check("our side is the grantor", table.concat(quote.possibleArgs, ":"), "7:3")
		local item = itemOfKind(quote, DealItemTypes.AGREEMENTS)
		assert(item and item.owner == 7 and item.subType == borders and item.duration == 30)
		assert(trade.pending[3].gave.OPEN_BORDERS == 1 and trade.pending[3].floor == 26)
		local accept = table.remove(case, 1)
		local answer = fixture({ incoming = case })
		onIncoming(3, 7, DealProposalAction.ADJUSTED)
		check("only the priced grant closes", answer.copied ~= nil, accept)
	end
	reset()
end

-- A second activation inside the same turn is for Congress. The direct
-- favor market falls back to a single EQUALIZE when sessions are off.
do
	local segment, previous = nil, DB
	DB = { MakeHash = function(name) return name end }
	Game.GetCurrentTurnSegment = function() return segment end
	local request = { kind = "favor_market", subject = 3, verb = "sell:FAVOR=150;1,2,4", x = 250 }
	for _, phase in ipairs({ "TURNSEG_WORLDCONGRESS_1", "TURNSEG_WORLDCONGRESS_2",
			"TURNSEG_WORLDCONGRESS_RESOLUTION" }) do
		segment = phase
		for _, kind in ipairs({ "favor_market", "luxury_market", "sell", "buy" }) do
			reset()
			local draft, player = fixture()
			local prior = { turn = 66 }
			trade.pending[3] = prior
			local row = kind == "favor_market" and request or { kind = kind, subject = 3, verb = "FAVOR=20", x = 75 }
			local done, why = applyOrder(player, 7, row, 81)
			assert(not done and why == "trade_during_congress", phase .. " " .. kind .. " " .. tostring(why))
			assert(#draft.calls == 0 and trade.pending[3] == prior and trade.asked[3] == nil)
		end
	end
	for _, normal in ipairs({ "TURNSEG_GAMEPLAY", false }) do
		reset()
		segment = normal
		if not normal then Game.GetCurrentTurnSegment = function() error("no segment API") end end
		local draft, player = fixture()
		assert(applyOrder(player, 7, request, 81))
		assert(#draft.sends == 1 and draft.sends[1][1] == DealProposalAction.EQUALIZE)
		assert(trade.pending[3].gave.FAVOR == 150 and trade.pending[3].floor == 250)
	end
	Game.GetCurrentTurnSegment, DB = nil, previous
end

-- ─── the ask ────────────────────────────────────────────────────────────────
-- A luxury copy and a favor block go into the outgoing deal the way the
-- shipped screen puts them there, the package validates, and the rival is
-- asked to price it with EQUALIZE — never PROPOSED, never a session.
reset()
local ask, askPlayer = fixture({ possible = { RESOURCE_DYES = 2 } })
local ok, why = sellOrder(7, 3, askPlayer, 50, "RESOURCE_DYES=1,FAVOR=10", 60)
check("ask is submitted", ok, true)
check("ask says asked", why, "sell_asked")
check("ask clears the outgoing deal first", ask.clearArgs[1], "outgoing")
check("ask names both players", ask.clearArgs[2] .. ":" .. ask.clearArgs[3], "7:3")
local dyes = itemOfKind(ask, DealItemTypes.RESOURCES)
check("luxury item is ours", dyes and dyes.owner, 7)
check("luxury item carries the engine's type", dyes and dyes.valueType, 12)
check("luxury item runs thirty turns", dyes and dyes.duration, 30)
check("luxury item amount", dyes and dyes.amount, 1)
local favor = itemOfKind(ask, DealItemTypes.FAVOR)
check("favor item is ours", favor and favor.owner, 7)
check("favor is a lump", favor and favor.duration, 0)
check("favor amount", favor and favor.amount, 10)
check("package validates before it is sent", callAt(ask, "validate") < callAt(ask, "send_equalize"), true)
check("the ask is EQUALIZE", ask.sends[1][1], "equalize")
check("the ask names both players", ask.sends[1][2] .. ":" .. ask.sends[1][3], "7:3")
check("no PROPOSED goes out on the ask", callAt(ask, "send_proposed"), nil)
check("no session opens", rawget(_G, "SESSION_OPENED"), nil)
check("the ask is pending", trade.pending[3] ~= nil, true)
check("the pending ask keeps the floor", trade.pending[3].floor, 60)
check("the pending ask keeps what was offered", trade.pending[3].gave["RESOURCES:12"], 1)
check("the pending ask keeps the favor", trade.pending[3].gave["FAVOR"], 10)
check("the offer is in the ledger", eventField(lastEvent("deal_offer"), "submitted"), "true")
check("the offer says what it gave", eventField(lastEvent("deal_offer"), "gave"), "RESOURCE_DYES=1x30,FAVOR=10")

-- A second ask to the same rival while the first is unanswered is refused
-- and does not touch the working deal.
local again, againPlayer = fixture({ possible = { RESOURCE_DYES = 2 } })
ok, why = sellOrder(7, 3, againPlayer, 51, "RESOURCE_DYES=1", 30)
check("a pending ask is not repeated", ok, false)
check("a pending ask says why", why, "sell_pending")
check("a pending ask sends nothing", again.sends, nil)

-- ─── the answer ─────────────────────────────────────────────────────────────
-- The rival returns exactly our items and puts 90 gold against them: the
-- shipped click — copy incoming over outgoing, then ACCEPTED.
local answer = fixture({ incoming = {
	{ kind = DealItemTypes.RESOURCES, from = 7, duration = 30, amount = 1, valueType = 12 },
	{ kind = DealItemTypes.FAVOR, from = 7, duration = 0, amount = 10 },
	{ kind = DealItemTypes.GOLD, from = 3, duration = 0, amount = 90 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("a fair answer is copied over the outgoing deal", answer.copied and answer.copied[2], 3)
check("a fair answer is accepted", answer.sends and answer.sends[1][1], "accepted")
check("the accept names both players", answer.sends[1][2] .. ":" .. answer.sends[1][3], "7:3")
check("the answer settles the ask", trade.pending[3], nil)
check("the close is in the ledger", eventField(lastEvent("deal_closed"), "gold"), "90")
check("the close records the send", eventField(lastEvent("deal_closed"), "sent"), "true")
check("the close names the original sale", eventField(lastEvent("deal_closed"), "asked_verb"), "RESOURCE_DYES=1,FAVOR=10")
check("the close names its original turn", eventField(lastEvent("deal_closed"), "asked_turn"), "50")
check("the response is in the ledger", eventField(lastEvent("deal_response"), "closable"), "true")

-- After a close the same rival is on cooldown, then free again.
local cool, coolPlayer = fixture({ possible = { RESOURCE_DYES = 2 } })
ok, why = sellOrder(7, 3, coolPlayer, 51, "RESOURCE_DYES=1", 30)
check("a just-closed rival is on cooldown", why, "sell_cooldown")
check("cooldown sends nothing", cool.sends, nil)
local free, freePlayer = fixture({ possible = { RESOURCE_DYES = 2 } })
ok, why = sellOrder(7, 3, freePlayer, 53, "RESOURCE_DYES=1", 30)
check("the cooldown ends", ok, true)
check("a fresh ask goes out", free.sends[1][1], "equalize")

-- ─── declined answers ───────────────────────────────────────────────────────
-- Below the floor: nothing sent, the outgoing deal cleared, the ask settled.
local low = fixture({ incoming = {
	{ kind = DealItemTypes.RESOURCES, from = 7, duration = 30, amount = 1, valueType = 12 },
	{ kind = DealItemTypes.GOLD, from = 3, duration = 0, amount = 20 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("a lowball is not accepted", low.sends, nil)
check("a lowball clears the outgoing deal", low.clearArgs and low.clearArgs[1], "outgoing")
check("a lowball settles the ask", trade.pending[3], nil)
check("the decline is in the ledger", eventField(lastEvent("deal_declined"), "worth"), "20")
check("the decline names the original sale", eventField(lastEvent("deal_declined"), "asked_verb"), "RESOURCE_DYES=1")
check("the decline belongs to the new ask", eventField(lastEvent("deal_declined"), "asked_turn"), "53")

-- Per-turn gold counts at 25× — 3 a turn clears a floor of 60.
reset()
local gptAsk, gptAskPlayer = fixture({ possible = { RESOURCE_DYES = 2 } })
sellOrder(7, 3, gptAskPlayer, 60, "RESOURCE_DYES=1", 60)
local gpt = fixture({ incoming = {
	{ kind = DealItemTypes.RESOURCES, from = 7, duration = 30, amount = 1, valueType = 12 },
	{ kind = DealItemTypes.GOLD, from = 3, duration = 30, amount = 3 },
} })
onIncoming(3, 7, DealProposalAction.ACCEPTED)
check("gold per turn is priced at 25 a point", gpt.sends and gpt.sends[1][1], "accepted")
check("the per-turn close records the rate", eventField(lastEvent("deal_closed"), "gold_per_turn"), "3")

-- A foreign item on their side (an agreement) is not a sale, whatever the gold.
reset()
local foreignAsk, foreignAskPlayer = fixture({ possible = { RESOURCE_DYES = 2 } })
sellOrder(7, 3, foreignAskPlayer, 60, "RESOURCE_DYES=1", 30)
local foreign = fixture({ incoming = {
	{ kind = DealItemTypes.RESOURCES, from = 7, duration = 30, amount = 1, valueType = 12 },
	{ kind = DealItemTypes.AGREEMENTS, from = 3, duration = 30, amount = 0 },
	{ kind = DealItemTypes.GOLD, from = 3, duration = 0, amount = 300 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("a counter with an agreement is declined", foreign.sends, nil)
check("the foreign count is in the ledger", eventField(lastEvent("deal_declined"), "foreign"), "1")

-- Our side altered (fifty favor where ten was offered) is declined.
reset()
local moreAsk, moreAskPlayer = fixture({ possible = {} })
sellOrder(7, 3, moreAskPlayer, 60, "FAVOR=10", 10)
local more = fixture({ incoming = {
	{ kind = DealItemTypes.FAVOR, from = 7, duration = 0, amount = 50 },
	{ kind = DealItemTypes.GOLD, from = 3, duration = 0, amount = 300 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("a counter that takes more of ours is declined", more.sends, nil)
check("the mismatch is in the ledger", eventField(lastEvent("deal_declined"), "matches"), "false")

-- An extra item on our side (a luxury we never offered) is declined too.
reset()
local extraAsk, extraAskPlayer = fixture({ possible = {} })
sellOrder(7, 3, extraAskPlayer, 60, "FAVOR=10", 10)
local extra = fixture({ incoming = {
	{ kind = DealItemTypes.FAVOR, from = 7, duration = 0, amount = 10 },
	{ kind = DealItemTypes.RESOURCES, from = 7, duration = 30, amount = 1, valueType = 30 },
	{ kind = DealItemTypes.GOLD, from = 3, duration = 0, amount = 300 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("a counter that adds to ours is declined", extra.sends, nil)

-- EQUALIZE_FAILED is a no, however the deal reads.
reset()
local failAsk, failAskPlayer = fixture({ possible = { RESOURCE_DYES = 2 } })
sellOrder(7, 3, failAskPlayer, 60, "RESOURCE_DYES=1", 30)
local failed = fixture({ incoming = {
	{ kind = DealItemTypes.RESOURCES, from = 7, duration = 30, amount = 1, valueType = 12 },
	{ kind = DealItemTypes.GOLD, from = 3, duration = 0, amount = 300 },
} })
onIncoming(3, 7, DealProposalAction.EQUALIZE_FAILED)
check("an equalize failure is declined", failed.sends, nil)
check("an equalize failure settles the ask", trade.pending[3], nil)

-- ─── answers nobody asked for ───────────────────────────────────────────────
-- A rival's own proposal is logged and left alone: no accept, no clear.
reset()
local theirs = fixture({ incoming = {
	{ kind = DealItemTypes.GOLD, from = 5, duration = 0, amount = 500 },
	{ kind = DealItemTypes.RESOURCES, from = 7, duration = 30, amount = 1, valueType = 12 },
} })
onIncoming(5, 7, DealProposalAction.PROPOSED)
check("a rival's proposal is not accepted", theirs.sends, nil)
check("a rival's proposal is not cleared", theirs.clearArgs, nil)
check("a rival's proposal is still in the ledger", eventField(lastEvent("deal_response"), "asked"), "false")

-- An answer addressed to someone else is ignored outright.
local other = fixture({ incoming = {} })
onIncoming(3, 9, DealProposalAction.ACCEPTED)
check("another seat's deal is ignored", other.dealArgs, nil)

-- ─── an ask the engine never answers ────────────────────────────────────────
-- Dropped after `TradeResponseTurns` so it cannot hold the working deal
-- against the peace arm; the per-rival cooldown still runs from the ask.
reset()
local stale, stalePlayer = fixture({ possible = { RESOURCE_DYES = 2 } })
sellOrder(7, 3, stalePlayer, 60, "RESOURCE_DYES=1", 30)
local early, earlyPlayer = fixture({ possible = { RESOURCE_DYES = 2 } })
ok, why = sellOrder(7, 3, earlyPlayer, 61, "RESOURCE_DYES=1", 30)
check("an ask waits for its answer", why, "sell_pending")
local drop, dropPlayer = fixture({ possible = { RESOURCE_DYES = 2 } })
ok, why = sellOrder(7, 3, dropPlayer, 63, "RESOURCE_DYES=1", 30)
check("an unanswered ask expires", ok, true)
check("the expiry is in the ledger", eventField(lastEvent("deal_expired"), "asked_turn"), "60")
check("the new ask goes out", drop.sends[1][1], "equalize")

-- ─── an engine that answers inside the ask ──────────────────────────────────
-- Whether the answer comes back on a later event batch or synchronously from
-- inside `SendWorkingDeal`, the ask is already registered and the close lands.
reset()
local inline, inlinePlayer = fixture({ possible = { RESOURCE_DYES = 2 }, answerInline = {
	{ kind = DealItemTypes.RESOURCES, from = 7, duration = 30, amount = 1, valueType = 12 },
	{ kind = DealItemTypes.GOLD, from = 3, duration = 0, amount = 120 },
} })
ok, why = sellOrder(7, 3, inlinePlayer, 80, "RESOURCE_DYES=1", 60)
check("an inline answer still reports the ask", why, "sell_asked")
check("an inline answer is accepted", inline.sends[2] and inline.sends[2][1], "accepted")
check("an inline answer settles the ask", trade.pending[3], nil)
check("an inline close is in the ledger", eventField(lastEvent("deal_closed"), "gold"), "120")

-- ─── item shapes ────────────────────────────────────────────────────────────
-- A stockpiled strategic is a lump, clipped to what the engine allows.
reset()
local iron, ironPlayer = fixture({ possible = { RESOURCE_IRON = 12 }, resourceMax = 12 })
ok, why = sellOrder(7, 3, ironPlayer, 70, "RESOURCE_IRON=20", 20)
check("a strategic block is asked", ok, true)
local ironItem = itemOfKind(iron, DealItemTypes.RESOURCES)
check("a stockpiled strategic is a lump", ironItem and ironItem.duration, 0)
check("a strategic block is clipped to the engine's maximum", ironItem and ironItem.amount, 12)
check("the pending ask keeps the clipped amount", trade.pending[3].gave["RESOURCES:44"], 12)

-- Favor is clipped to the bank the engine reports.
reset()
local bank, bankPlayer = fixture({ favorMax = 35 })
sellOrder(7, 3, bankPlayer, 70, "FAVOR=150", 150)
local bankItem = itemOfKind(bank, DealItemTypes.FAVOR)
check("favor is clipped to the bank", bankItem and bankItem.amount, 35)

-- A resource the engine will not let us trade is left out; nothing to sell
-- is a named refusal that starts the cooldown rather than re-asking.
reset()
local none, nonePlayer = fixture({ possible = {} })
ok, why = sellOrder(7, 3, nonePlayer, 70, "RESOURCE_DYES=1", 30)
check("nothing tradeable is refused", ok, false)
check("nothing tradeable is named", why, "nothing_tradeable")
check("nothing tradeable sends nothing", none.sends, nil)
check("nothing tradeable starts the cooldown", trade.asked[3], 70)
check("nothing tradeable leaves no pending ask", trade.pending[3], nil)

-- An unknown resource type is a named refusal.
reset()
local unknown, unknownPlayer = fixture({ possible = {} })
ok, why = sellOrder(7, 3, unknownPlayer, 70, "RESOURCE_UNOBTAINIUM=1", 30)
check("an unknown resource is refused", ok, false)
check("an unknown resource is named", why, "unknown_resource:RESOURCE_UNOBTAINIUM")

-- An invalid package is not sent.
reset()
local invalid, invalidPlayer = fixture({ possible = { RESOURCE_DYES = 2 }, dealValid = false })
ok, why = sellOrder(7, 3, invalidPlayer, 70, "RESOURCE_DYES=1", 30)
check("an invalid package is refused", ok, false)
check("an invalid package is named", why, "invalid_deal")
check("an invalid package sends nothing", invalid.sends, nil)

-- ─── the work sale ──────────────────────────────────────────────────────────
-- A placed Great Work goes into the deal the way the shipped screen's own
-- click puts it there (`OnClickAvailableGreatWork`): SubType carries the
-- `GameInfo.GreatWorks` row, ValueType the work INSTANCE, no amount and no
-- duration. The ask registers the instance under a `GREATWORK:` key and the
-- handler counts the item's PRESENCE as its quantity — a work's GetAmount is
-- zero, and matching that zero against the offered 1 declined every sale in
-- the first draft of this arm.
reset()
local workAsk, workAskPlayer = fixture({
	possibleWorks = { { ForType = 4009, ForTypeDescriptionID = 61 } },
})
ok, why = sellOrder(7, 3, workAskPlayer, 70, "GREATWORK_POE_1=1", 50)
check("a work ask is submitted", ok, true)
check("a work ask says asked", why, "sell_asked")
local workItem = itemOfKind(workAsk, DealItemTypes.GREATWORK)
check("the work item is ours", workItem and workItem.owner, 7)
check("the work item carries the instance", workItem and workItem.valueType, 4009)
check("the work item carries its database row", workItem and workItem.subType, 61)
check("the pending ask keys the instance", trade.pending[3].gave["GREATWORK:4009"], 1)
check("the work offer names the work", eventField(lastEvent("deal_offer"), "gave"), "GREATWORK_POE_1=1")

-- The rival returns exactly the work — amount 0, as the engine reports items
-- with no quantity — against gold at the floor: accepted.
local workAnswer = fixture({ incoming = {
	{ kind = DealItemTypes.GREATWORK, from = 7, duration = 0, amount = 0, valueType = 4009 },
	{ kind = DealItemTypes.GOLD, from = 3, duration = 0, amount = 140 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("a fair work answer is accepted", workAnswer.sends and workAnswer.sends[1][1], "accepted")
check("the work close is in the ledger", eventField(lastEvent("deal_closed"), "gold"), "140")

-- Below the floor the work stays home.
reset()
local workLowAsk, workLowAskPlayer = fixture({
	possibleWorks = { { ForType = 4009, ForTypeDescriptionID = 61 } },
})
sellOrder(7, 3, workLowAskPlayer, 80, "GREATWORK_POE_1=1", 50)
local workLow = fixture({ incoming = {
	{ kind = DealItemTypes.GREATWORK, from = 7, duration = 0, amount = 0, valueType = 4009 },
	{ kind = DealItemTypes.GOLD, from = 3, duration = 0, amount = 20 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("a lowball on a work is not accepted", workLow.sends, nil)
check("a lowball on a work settles the ask", trade.pending[3], nil)

-- A different work instance on our side is not what was offered.
reset()
local workSwapAsk, workSwapAskPlayer = fixture({
	possibleWorks = { { ForType = 4009, ForTypeDescriptionID = 61 } },
})
sellOrder(7, 3, workSwapAskPlayer, 90, "GREATWORK_POE_1=1", 50)
local workSwap = fixture({ incoming = {
	{ kind = DealItemTypes.GREATWORK, from = 7, duration = 0, amount = 0, valueType = 4010 },
	{ kind = DealItemTypes.GOLD, from = 3, duration = 0, amount = 140 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("a swapped work is declined", workSwap.sends, nil)
check("the swap mismatch is in the ledger", eventField(lastEvent("deal_declined"), "matches"), "false")

-- A work the database does not know is a named refusal; one the engine will
-- not put in a deal right now is nothing tradeable.
reset()
local workUnknown, workUnknownPlayer = fixture({})
ok, why = sellOrder(7, 3, workUnknownPlayer, 90, "GREATWORK_NOT_A_WORK=1", 50)
check("an unknown work is refused", ok, false)
check("an unknown work is named", why, "unknown_great_work:GREATWORK_NOT_A_WORK")
reset()
local workNone, workNonePlayer = fixture({ possibleWorks = {} })
ok, why = sellOrder(7, 3, workNonePlayer, 90, "GREATWORK_POE_1=1", 50)
check("a work the engine withholds is nothing tradeable", why, "nothing_tradeable")

-- ─── guards ─────────────────────────────────────────────────────────────────
reset()
local unmet, unmetPlayer = fixture({ met = false })
ok, why = sellOrder(7, 3, unmetPlayer, 70, "FAVOR=10", 10)
check("an unmet rival is refused", why, "sell_not_met")
local war, warPlayer = fixture({ atWar = true })
ok, why = sellOrder(7, 3, warPlayer, 70, "FAVOR=10", 10)
check("a rival at war is refused", why, "sell_at_war")
local minor, minorPlayer = fixture({ major = false })
ok, why = sellOrder(7, 3, minorPlayer, 70, "FAVOR=10", 10)
check("a city-state is refused", why, "sell_not_major")
local unmapped, unmappedPlayer = fixture({})
ok, why = applyOrder(unmappedPlayer, 7, { kind = "sell", verb = "FAVOR=10", x = 10 }, 70)
check("an unmapped seat is refused", why, "sell_target_unmapped")
local hostPending, hostPendingPlayer = fixture({ hostPending = true })
ok, why = sellOrder(7, 3, hostPendingPlayer, 70, "FAVOR=10", 10)
check("an engine-pending deal is refused", why, "sell_host_pending")
check("no guard opened a session", rawget(_G, "SESSION_OPENED"), nil)

-- ─── the passage purchase ───────────────────────────────────────────────────
-- The buy arm is the sale's mirror image: one AGREEMENTS item FROM the rival,
-- subtype OPEN_BORDERS, thirty turns, EQUALIZE — and the handler closes only
-- when the answer holds exactly that agreement against our gold at or under
-- the ceiling the order carried.
local function buyOrder(pid, subject, player, turn, ceiling)
	return applyOrder(player, pid, {
		kind = "buy", subject = tostring(subject), verb = "OPEN_BORDERS", x = ceiling, y = 0,
	}, turn)
end

reset()
local basks, basksPlayer = fixture({})
ok, why = buyOrder(7, 3, basksPlayer, 90, 80)
check("buy ask is submitted", ok, true)
check("buy ask says asked", why, "buy_asked")
local agreement = itemOfKind(basks, DealItemTypes.AGREEMENTS)
check("the agreement is THEIRS to grant", agreement and agreement.owner, 3)
check("the agreement is open borders", agreement and agreement.subType, "open_borders")
check("the agreement runs thirty turns", agreement and agreement.duration, 30)
check("buy validates before it is sent", callAt(basks, "validate") < callAt(basks, "send_equalize"), true)
check("the buy ask is EQUALIZE", basks.sends[1][1], "equalize")
check("no PROPOSED goes out on the buy", callAt(basks, "send_proposed"), nil)
check("no session opens on the buy", rawget(_G, "SESSION_OPENED"), nil)
check("the buy is pending", trade.pending[3] ~= nil, true)
check("the pending buy keeps the ceiling", trade.pending[3].ceiling, 80)
check("the pending buy knows its direction", trade.pending[3].direction, "buy")
check("the buy offer is in the ledger", eventField(lastEvent("deal_offer"), "direction"), "buy")

-- A sale to the same rival while the buy is unanswered shares the one
-- working deal and is refused, not silently clobbered.
local bblock, bblockPlayer = fixture({ possible = { RESOURCE_DYES = 2 } })
ok, why = sellOrder(7, 3, bblockPlayer, 91, "RESOURCE_DYES=1", 30)
check("a pending buy blocks a sale to the same rival", why, "sell_pending")

-- The rival prices the passage at 55 lump: under the ceiling, closed.
local grant = fixture({ incoming = {
	{ kind = DealItemTypes.AGREEMENTS, from = 3, duration = 30, subType = "open_borders" },
	{ kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 55 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("a fair price is copied over the outgoing deal", grant.copied and grant.copied[2], 3)
check("a fair price is accepted", grant.sends and grant.sends[1][1], "accepted")
check("the answer settles the buy", trade.pending[3], nil)
check("the buy close is in the ledger", eventField(lastEvent("deal_closed"), "pay"), "55")
check("the buy close knows its direction", eventField(lastEvent("deal_closed"), "direction"), "buy")

-- Above the ceiling: declined, cleared, settled.
reset()
local pricedAsk, pricedAskPlayer = fixture({})
buyOrder(7, 3, pricedAskPlayer, 96, 80)
local priced = fixture({ incoming = {
	{ kind = DealItemTypes.AGREEMENTS, from = 3, duration = 30, subType = "open_borders" },
	{ kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 200 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("a price above the ceiling is declined", priced.sends, nil)
check("the decline clears the outgoing deal", priced.clearArgs and priced.clearArgs[1], "outgoing")
check("the decline settles the buy", trade.pending[3], nil)
check("the overask is in the ledger", eventField(lastEvent("deal_declined"), "pay"), "200")

-- Our per-turn gold is priced at the same 25× book as theirs: 3 a turn is 75.
reset()
local gptBuyAsk, gptBuyAskPlayer = fixture({})
buyOrder(7, 3, gptBuyAskPlayer, 102, 80)
local gptBuy = fixture({ incoming = {
	{ kind = DealItemTypes.AGREEMENTS, from = 3, duration = 30, subType = "open_borders" },
	{ kind = DealItemTypes.GOLD, from = 7, duration = 30, amount = 3 },
} })
onIncoming(3, 7, DealProposalAction.ACCEPTED)
check("our per-turn gold is priced at 25 a point", gptBuy.sends and gptBuy.sends[1][1], "accepted")

-- Their own gold inside a buy answer is foreign, whatever else it holds.
reset()
local oddAsk, oddAskPlayer = fixture({})
buyOrder(7, 3, oddAskPlayer, 108, 80)
local odd = fixture({ incoming = {
	{ kind = DealItemTypes.AGREEMENTS, from = 3, duration = 30, subType = "open_borders" },
	{ kind = DealItemTypes.GOLD, from = 3, duration = 0, amount = 10 },
	{ kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 20 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("their gold in a buy answer is foreign", odd.sends, nil)
check("the foreign gold is counted", eventField(lastEvent("deal_declined"), "foreign"), "1")

-- An answer that keeps the agreement off the table is not a purchase.
reset()
local bareAsk, bareAskPlayer = fixture({})
buyOrder(7, 3, bareAskPlayer, 114, 80)
local bare = fixture({ incoming = {
	{ kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 20 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("no agreement, no purchase", bare.sends, nil)
check("the missing agreement is a mismatch", eventField(lastEvent("deal_declined"), "matches"), "false")

-- An answer that takes more than gold from us is walked away from.
reset()
local grabAsk, grabAskPlayer = fixture({})
buyOrder(7, 3, grabAskPlayer, 120, 80)
local grab = fixture({ incoming = {
	{ kind = DealItemTypes.AGREEMENTS, from = 3, duration = 30, subType = "open_borders" },
	{ kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 20 },
	{ kind = DealItemTypes.RESOURCES, from = 7, duration = 30, amount = 1, valueType = 30 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("an answer that takes our luxury is declined", grab.sends, nil)

-- ─── buy guards ─────────────────────────────────────────────────────────────
reset()
local already, alreadyPlayer = fixture({ alreadyOpen = true })
ok, why = buyOrder(7, 3, alreadyPlayer, 126, 80)
check("borders already open are not bought twice", why, "buy_already_open")
local bwar, bwarPlayer = fixture({ atWar = true })
ok, why = buyOrder(7, 3, bwarPlayer, 126, 80)
check("a rival at war sells no passage", why, "buy_at_war")
local bminor, bminorPlayer = fixture({ major = false })
ok, why = buyOrder(7, 3, bminorPlayer, 126, 80)
check("a city-state's passage is not a deal", why, "buy_not_major")
local bitem, bitemPlayer = fixture({})
ok, why = applyOrder(bitemPlayer, 7, { kind = "buy", subject = "3", verb = "AMBER", x = 80 }, 126)
check("only open borders is bought", why, "buy_unknown_item")
local binvalid, binvalidPlayer = fixture({ dealValid = false })
ok, why = buyOrder(7, 4, binvalidPlayer, 126, 80)
check("an invalid buy package is refused", why, "invalid_deal")
check("an invalid buy starts the cooldown", trade.asked[4], 126)
check("no buy guard opened a session", rawget(_G, "SESSION_OPENED"), nil)

-- ─── the luxury purchase ────────────────────────────────────────────────────
-- The same arm, the other item: the rival's own tradeable list (owner first)
-- is read for a luxury the host says we hold none of, and ONE copy of it goes
-- in as THEIR resource item for thirty turns with nothing on our side.
-- EQUALIZE as before; the handler closes only when their side is exactly
-- that copy against our gold at or under the ceiling.
local function luxuryOrder(pid, subject, player, turn, ceiling, verb)
	return applyOrder(player, pid, {
		kind = "buy", subject = tostring(subject), verb = verb or "LUXURY_ANY", x = ceiling, y = 0,
	}, turn)
end

reset()
local lasks, lasksPlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1 } })
ok, why = luxuryOrder(7, 3, lasksPlayer, 130, 200)
check("luxury ask is submitted", ok, true)
check("luxury ask says asked", why, "buy_asked")
check("the rival's table is read, owner first", lasks.possibleArgs[1] .. ":" .. lasks.possibleArgs[2], "3:7")
local copy = itemOfKind(lasks, DealItemTypes.RESOURCES)
check("the copy is THEIRS to give", copy and copy.owner, 3)
check("the copy carries the engine's type", copy and copy.valueType, 3)
check("the copy is one copy", copy and copy.amount, 1)
check("the copy runs thirty turns", copy and copy.duration, 30)
check("nothing of ours goes on the table", #lasks.items, 1)
check("luxury ask validates before it is sent", callAt(lasks, "validate") < callAt(lasks, "send_equalize"), true)
check("the luxury ask is EQUALIZE", lasks.sends[1][1], "equalize")
check("no PROPOSED goes out on the luxury ask", callAt(lasks, "send_proposed"), nil)
check("no session opens on the luxury ask", rawget(_G, "SESSION_OPENED"), nil)
check("the luxury ask is pending", trade.pending[3] ~= nil, true)
check("the pending luxury ask keeps the ceiling", trade.pending[3].ceiling, 200)
check("the pending luxury ask knows its direction", trade.pending[3].direction, "buy")
check("the pending luxury ask knows what it wants", trade.pending[3].want, "RESOURCES:3")
check("the pending luxury ask names the copy", trade.pending[3].verb, "RESOURCE_AMBER")
check("the luxury offer is in the ledger", eventField(lastEvent("deal_offer"), "want"), "RESOURCE_AMBER")
check("the luxury offer keeps its direction", eventField(lastEvent("deal_offer"), "direction"), "buy")

-- A copy we already hold is skipped; the one we lack is asked for.
reset()
local skip, skipPlayer = fixture({
	theirPossible = { RESOURCE_AMBER = 1, RESOURCE_JADE = 1 }, own = { RESOURCE_AMBER = 1 },
})
ok, why = luxuryOrder(7, 3, skipPlayer, 136, 200)
check("an owned luxury is skipped", ok, true)
local lacking = itemOfKind(skip, DealItemTypes.RESOURCES)
check("the luxury we lack is the one asked for", lacking and lacking.valueType, 18)
check("the skipped copy is not on the table", #skip.items, 1)

do
	local function asking(stock, turn, verb)
		reset()
		local _, buyer = fixture({ theirPossible = stock })
		check("the luxury order was accepted", luxuryOrder(7, 3, buyer, turn, 200, verb), true)
		return trade.pending[3].verb
	end
	trade.unpriced[3] = { RESOURCE_AMBER = 130 }
	local stock = { RESOURCE_AMBER = 3, RESOURCE_JADE = 1 }
	check("try fresh Jade before unpriced Amber", asking(stock, 136), "RESOURCE_JADE")
	check("a named ask keeps its copy", asking(stock, 136, "RESOURCE_AMBER"), "RESOURCE_AMBER")
	check("the remaining listing is still usable", asking({ RESOURCE_AMBER = 3 }, 136), "RESOURCE_AMBER")
	check("the largest stock wins again after two rounds", asking(stock, 148), "RESOURCE_AMBER")
	trade.unpriced[3] = nil
end

-- A named luxury is bought by name; a name the rival lacks is a refusal.
reset()
local named, namedPlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1, RESOURCE_JADE = 1 } })
ok, why = luxuryOrder(7, 3, namedPlayer, 142, 200, "RESOURCE_JADE")
check("a named luxury is bought", ok, true)
local jade = itemOfKind(named, DealItemTypes.RESOURCES)
check("the named luxury is the one asked for", jade and jade.valueType, 18)
check("the named ask knows what it wants", trade.pending[3].want, "RESOURCES:18")
reset()
local unheld, unheldPlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1 } })
ok, why = luxuryOrder(7, 3, unheldPlayer, 142, 200, "RESOURCE_JADE")
check("a named luxury the rival lacks is refused", why, "buy_no_luxury")
ok, why = luxuryOrder(7, 4, unheldPlayer, 142, 200, "RESOURCE_BOGUS")
check("a name the ruleset lacks is unknown", why, "buy_unknown_item")

-- A planner bid is for a particular copy. A rival may improve either
-- component of the price, but cannot trade our reserves for higher income.
;(function()
	local function bid(cash, income, turns, item, extra, payer)
		reset()
		local request, player = fixture({ theirPossible = { RESOURCE_AMBER = 4, RESOURCE_JADE = 1 } })
		local sent = applyOrder(player, 7, {
			kind = "buy", subject = "3", verb = "RESOURCE_JADE;GPT_CAP=1", x = 51, y = 26,
		}, 142)
		assert(sent and itemOfKind(request, DealItemTypes.RESOURCES).valueType == 18)
		local offer = lastEvent("deal_offer")
		assert(eventField(offer, "verb") == "RESOURCE_JADE")
		assert(eventField(offer, "ceiling") == "51" and eventField(offer, "gold_cap") == "26")
		assert(eventField(offer, "gpt_cap") == "1" and eventField(offer, "submitted") == "true")
		local terms = {
			{ kind = DealItemTypes.RESOURCES, from = 3, duration = turns or 30, amount = 1, valueType = item or 18 },
		}
		if cash > 0 then terms[#terms+1] = { kind = DealItemTypes.GOLD, from = payer or 7, duration = 0, amount = cash } end
		if income > 0 then terms[#terms+1] = { kind = DealItemTypes.GOLD, from = 7, duration = 30, amount = income } end
		if extra then terms[#terms+1] = extra end
		local answer = fixture({ incoming = terms })
		onIncoming(3, 7, DealProposalAction.ADJUSTED)
		return answer.sends and answer.sends[1] and answer.sends[1][1] == "accepted" or false
	end
	check("a full term at both caps closes", bid(26,1), true)
	check("a cheaper Jade copy closes", bid(11,0), true)
	check("a bigger lump is refused under the total", bid(27,0), false)
	check("higher income is refused under the total", bid(0,2), false)
	check("a shorter supply cannot close", bid(10,0,29), false)
	check("an Amber substitution cannot close", bid(10,0,30,3), false)
	check("a third party cannot pay for the copy", bid(10,0,30,18,nil,4), false)
	check("a late extra item invalidates a complete quote", bid(11,0,30,18,
		{ kind = DealItemTypes.RESOURCES, from = 7, duration = 30, amount = 1, valueType = 3 }), false)
	reset()
	local _, player = fixture({ theirPossible = { RESOURCE_JADE = 1 } })
	local _, invalid = luxuryOrder(7, 3, player, 142, 26, "RESOURCE_JADE;GPT_CAP=1")
	check("a damaged bid is refused", invalid, "buy_invalid_budget")
end)()

-- A strategic on their table is not a luxury; nothing lacking is a named
-- refusal that starts the cooldown and leaves nothing in flight.
reset()
local strat, stratPlayer = fixture({ theirPossible = { RESOURCE_IRON = 5 } })
ok, why = luxuryOrder(7, 3, stratPlayer, 148, 200)
check("a strategic is not a luxury purchase", why, "buy_no_luxury")
reset()
local none, nonePlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1 }, own = { RESOURCE_AMBER = 2 } })
ok, why = luxuryOrder(7, 3, nonePlayer, 148, 200)
check("nothing lacking, nothing bought", ok, false)
check("nothing lacking says why", why, "buy_no_luxury")
check("nothing lacking starts the cooldown", trade.asked[3], 148)
check("nothing lacking leaves no pending ask", trade.pending[3], nil)
check("nothing lacking sends nothing", none.sends, nil)
check("nothing lacking clears the working deal", none.clearArgs and none.clearArgs[1], "outgoing")
check("nothing lacking is in the ledger", eventField(lastEvent("deal_offer"), "reason"), "buy_no_luxury")

-- A copy this lane is selling to anyone is not bought back.
reset()
trade.pending[5] = { turn = 154, floor = 10, gave = { ["RESOURCES:3"] = 1 }, verb = "RESOURCE_AMBER=1x30" }
local busy, busyPlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1 } })
ok, why = luxuryOrder(7, 3, busyPlayer, 154, 200)
check("a copy on sale elsewhere is not bought", why, "buy_no_luxury")

-- The rival prices the copy at 6 a turn: 150 by the 25× book, under the
-- ceiling, closed — and the ledger says which way the gold went.
reset()
local fairAsk, fairAskPlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1 } })
luxuryOrder(7, 3, fairAskPlayer, 160, 200)
local fair = fixture({ incoming = {
	{ kind = DealItemTypes.RESOURCES, from = 3, duration = 30, amount = 1, valueType = 3 },
	{ kind = DealItemTypes.GOLD, from = 7, duration = 30, amount = 6 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("a fair copy price is copied over the outgoing deal", fair.copied and fair.copied[2], 3)
check("a fair copy price is accepted", fair.sends and fair.sends[1][1], "accepted")
check("the answer settles the luxury buy", trade.pending[3], nil)
check("the luxury close is in the ledger", eventField(lastEvent("deal_closed"), "pay"), "150")
check("the luxury close knows its direction", eventField(lastEvent("deal_closed"), "direction"), "buy")
check("the luxury close names the copy", eventField(lastEvent("deal_closed"), "want"), "RESOURCES:3")
check("the luxury close names the resource", eventField(lastEvent("deal_closed"), "gave"), "RESOURCE_AMBER")
check("the purchase keeps its original request", eventField(lastEvent("deal_closed"), "asked_verb"), "LUXURY_ANY")
check("the purchase keeps its original turn", eventField(lastEvent("deal_closed"), "asked_turn"), "160")
check("the response records their side", eventField(lastEvent("deal_response"), "theirs"), "RESOURCES:3=1x30")

-- Above the ceiling: declined, cleared, settled.
reset()
local dearAsk, dearAskPlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1 } })
luxuryOrder(7, 3, dearAskPlayer, 166, 100)
local dear = fixture({ incoming = {
	{ kind = DealItemTypes.RESOURCES, from = 3, duration = 30, amount = 1, valueType = 3 },
	{ kind = DealItemTypes.GOLD, from = 7, duration = 30, amount = 6 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("a copy above the ceiling is declined", dear.sends, nil)
check("the dear decline clears the outgoing deal", dear.clearArgs and dear.clearArgs[1], "outgoing")
check("the dear decline settles the buy", trade.pending[3], nil)
check("the dear ask is in the ledger", eventField(lastEvent("deal_declined"), "pay"), "150")
check("the dear ask still matched", eventField(lastEvent("deal_declined"), "matches"), "true")

-- An answer that takes OUR luxury is walked away from.
reset()
local swapAsk, swapAskPlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1 } })
luxuryOrder(7, 3, swapAskPlayer, 172, 200)
local swap = fixture({ incoming = {
	{ kind = DealItemTypes.RESOURCES, from = 3, duration = 30, amount = 1, valueType = 3 },
	{ kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 20 },
	{ kind = DealItemTypes.RESOURCES, from = 7, duration = 30, amount = 1, valueType = 30 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("an answer that takes our luxury is declined", swap.sends, nil)
check("our luxury on the table is a mismatch", eventField(lastEvent("deal_declined"), "matches"), "false")

-- A different copy than the one asked for, or two of them, is not the deal.
reset()
local otherAsk, otherAskPlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1 } })
luxuryOrder(7, 3, otherAskPlayer, 178, 200)
local other = fixture({ incoming = {
	{ kind = DealItemTypes.RESOURCES, from = 3, duration = 30, amount = 1, valueType = 18 },
	{ kind = DealItemTypes.GOLD, from = 7, duration = 30, amount = 2 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("a different copy is declined", other.sends, nil)
reset()
local twoAsk, twoAskPlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1 } })
luxuryOrder(7, 3, twoAskPlayer, 184, 200)
local two = fixture({ incoming = {
	{ kind = DealItemTypes.RESOURCES, from = 3, duration = 30, amount = 2, valueType = 3 },
	{ kind = DealItemTypes.GOLD, from = 7, duration = 30, amount = 4 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("two copies are declined", two.sends, nil)

-- Their gold inside a luxury answer is foreign, as on the passage buy.
reset()
local oddLuxAsk, oddLuxAskPlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1 } })
luxuryOrder(7, 3, oddLuxAskPlayer, 190, 200)
local oddLux = fixture({ incoming = {
	{ kind = DealItemTypes.RESOURCES, from = 3, duration = 30, amount = 1, valueType = 3 },
	{ kind = DealItemTypes.GOLD, from = 3, duration = 0, amount = 10 },
	{ kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 20 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("their gold in a luxury answer is foreign", oddLux.sends, nil)
check("the foreign gold is counted on the luxury buy", eventField(lastEvent("deal_declined"), "foreign"), "1")

-- The luxury buy shares the passage buy's guards; open borders already held
-- do not bar it.
reset()
local lopen, lopenPlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1 }, alreadyOpen = true })
ok, why = luxuryOrder(7, 3, lopenPlayer, 196, 200)
check("open borders in hand do not bar a luxury buy", why, "buy_asked")
reset()
local lwar, lwarPlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1 }, atWar = true })
ok, why = luxuryOrder(7, 3, lwarPlayer, 196, 200)
check("a rival at war sells no luxury", why, "buy_at_war")
local lminor, lminorPlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1 }, major = false })
ok, why = luxuryOrder(7, 3, lminorPlayer, 196, 200)
check("a city-state's luxury is not a deal", why, "buy_not_major")
local linvalid, linvalidPlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1 }, itemValid = false })
ok, why = luxuryOrder(7, 4, linvalidPlayer, 196, 200)
check("an invalid copy item is refused", why, "resource_invalid")
check("an invalid copy item is removed", linvalid.removed and #linvalid.removed, 1)
check("an invalid copy item starts the cooldown", trade.asked[4], 196)
check("no luxury guard opened a session", rawget(_G, "SESSION_OPENED"), nil)

-- ─── the favor purchase ─────────────────────────────────────────────────────
-- `FAVOR=N` on the buy arm: THEIR favor, a lump clipped to the bank the
-- engine says they hold, EQUALIZE; the handler closes when their side holds
-- that much favor or more against our gold at or under the ceiling.
local function favorOrder(pid, subject, player, turn, ceiling, verb)
	return applyOrder(player, pid, {
		kind = "buy", subject = tostring(subject), verb = verb or "FAVOR=37", x = ceiling, y = 0,
	}, turn)
end

reset()
local fasks, fasksPlayer = fixture({})
ok, why = favorOrder(7, 3, fasksPlayer, 210, 296)
check("favor ask is submitted", ok, true)
check("favor ask says asked", why, "buy_asked")
local block = itemOfKind(fasks, DealItemTypes.FAVOR)
check("the favor is THEIRS to give", block and block.owner, 3)
check("the favor is the block asked", block and block.amount, 37)
check("the favor is a lump", block and block.duration, 0)
check("nothing of ours goes on the favor table", #fasks.items, 1)
check("the favor ask is EQUALIZE", fasks.sends[1][1], "equalize")
check("no PROPOSED goes out on the favor ask", callAt(fasks, "send_proposed"), nil)
check("the pending favor ask knows what it wants", trade.pending[3].want, "FAVOR")
check("the pending favor ask knows how much", trade.pending[3].want_amount, 37)
check("the pending favor ask keeps the ceiling", trade.pending[3].ceiling, 296)
check("the favor offer names the block", eventField(lastEvent("deal_offer"), "want"), "FAVOR=37")

-- Their bank is smaller than the ask: the block is clipped and the ceiling
-- shrinks with it; under ten points nothing is asked and the cooldown runs.
reset()
local fclip, fclipPlayer = fixture({ favorMax = 20 })
ok, why = favorOrder(7, 3, fclipPlayer, 216, 296)
check("a clipped favor ask is submitted", why, "buy_asked")
check("the clipped block is their bank", itemOfKind(fclip, DealItemTypes.FAVOR).amount, 20)
check("the clipped ceiling shrinks with it", trade.pending[3].ceiling, 160)
reset()
local fpoor, fpoorPlayer = fixture({ favorMax = 5 })
ok, why = favorOrder(7, 3, fpoorPlayer, 216, 296)
check("a near-empty bank is not worth the window", why, "buy_no_favor")
check("the empty favor item is removed", fpoor.removed and #fpoor.removed, 1)
check("a near-empty bank starts the cooldown", trade.asked[3], 216)
check("a near-empty bank sends nothing", fpoor.sends, nil)
ok, why = favorOrder(7, 4, fpoorPlayer, 216, 296, "FAVOR=0")
check("an empty block is unknown", why, "buy_unknown_item")

-- The rival prices 37 favor at 250 lump: under the ceiling, closed.
reset()
local ffair, ffairPlayer = fixture({})
favorOrder(7, 3, ffairPlayer, 222, 296)
local fgot = fixture({ incoming = {
	{ kind = DealItemTypes.FAVOR, from = 3, duration = 0, amount = 37 },
	{ kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 250 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("a fair favor price is accepted", fgot.sends and fgot.sends[1][1], "accepted")
check("the favor close is in the ledger", eventField(lastEvent("deal_closed"), "pay"), "250")
check("the favor close names what it wanted", eventField(lastEvent("deal_closed"), "want"), "FAVOR")
check("the answer settles the favor buy", trade.pending[3], nil)

-- A smaller block, a price over the ceiling, or anything of ours besides
-- gold: declined.
for _, case in ipairs({
	{ "a smaller favor block is declined", 30, 200, nil },
	{ "a favor price over the ceiling is declined", 37, 300, nil },
	{ "our favor slipped onto the table is declined", 37, 200,
		{ kind = DealItemTypes.FAVOR, from = 7, duration = 0, amount = 10 } },
}) do
	reset()
	local _, askPlayer = fixture({})
	favorOrder(7, 3, askPlayer, 228, 296)
	local answer = {
		{ kind = DealItemTypes.FAVOR, from = 3, duration = 0, amount = case[2] },
		{ kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = case[3] },
	}
	if case[4] ~= nil then answer[#answer + 1] = case[4] end
	local declined = fixture({ incoming = answer })
	onIncoming(3, 7, DealProposalAction.ADJUSTED)
	check(case[1], declined.sends, nil)
	check(case[1] .. " (settled)", trade.pending[3], nil)
end

-- ─── the strategic purchase ─────────────────────────────────────────────────
-- `RESOURCE_X=N` on the buy arm (`siege-buys-the-gun-resource`): THEIR
-- strategic X, a lump clipped to what their table offers, EQUALIZE; the
-- handler closes when their side holds that much or more against our gold at
-- or under the ceiling.
-- In a function of its own: the test chunk sits at Lua 5.1's 200-local
-- ceiling, which a `do` block does not lift.
;(function()
local function strategicOrder(pid, subject, player, turn, ceiling, verb)
	return applyOrder(player, pid, {
		kind = "buy", subject = tostring(subject), verb = verb or "RESOURCE_NITER=40", x = ceiling, y = 0,
	}, turn)
end

reset()
local sasks, sasksPlayer = fixture({ theirPossible = { RESOURCE_NITER = 82 } })
ok, why = strategicOrder(7, 3, sasksPlayer, 234, 600)
check("strategic ask is submitted", ok, true)
check("strategic ask says asked", why, "buy_asked")
check("the rival's strategic table is read, owner first",
	sasks.possibleArgs[1] .. ":" .. sasks.possibleArgs[2], "3:7")
local lump = itemOfKind(sasks, DealItemTypes.RESOURCES)
check("the strategic is THEIRS to give", lump and lump.owner, 3)
check("the strategic carries the engine's type", lump and lump.valueType, 46)
check("the strategic is the block asked", lump and lump.amount, 40)
check("the strategic is a lump", lump and lump.duration, 0)
check("nothing of ours goes on the strategic table", #sasks.items, 1)
check("the strategic ask is EQUALIZE", sasks.sends[1][1], "equalize")
check("no PROPOSED goes out on the strategic ask", callAt(sasks, "send_proposed"), nil)
check("the pending strategic ask knows what it wants", trade.pending[3].want, "RESOURCES:46")
check("the pending strategic ask knows how much", trade.pending[3].want_amount, 40)
check("the pending strategic ask is marked", trade.pending[3].strategic, true)
check("the pending strategic ask keeps the ceiling", trade.pending[3].ceiling, 600)
check("the strategic offer names the block", eventField(lastEvent("deal_offer"), "want"), "RESOURCE_NITER=40")

-- Their table offers less than the ask: the block is the offer and the
-- ceiling shrinks with it.
reset()
local sclip, sclipPlayer = fixture({ theirPossible = { RESOURCE_NITER = 25 } })
ok, why = strategicOrder(7, 3, sclipPlayer, 240, 600)
check("a clipped strategic ask is submitted", why, "buy_asked")
check("the clipped strategic block is their offer", itemOfKind(sclip, DealItemTypes.RESOURCES).amount, 25)
check("the clipped strategic ceiling shrinks with it", trade.pending[3].ceiling, 375)

-- Not on their table, a luxury named like a strategic, or a name the
-- ruleset lacks: refused, and the first two start the cooldown.
reset()
local snone, snonePlayer = fixture({ theirPossible = { RESOURCE_AMBER = 1 } })
ok, why = strategicOrder(7, 3, snonePlayer, 246, 600)
check("a strategic their table lacks is refused", why, "buy_no_strategic")
check("the refusal starts the cooldown", trade.asked[3], 246)
check("the refusal sends nothing", snone.sends, nil)
check("the refusal leaves no pending ask", trade.pending[3], nil)
reset()
ok, why = strategicOrder(7, 3, snonePlayer, 246, 600, "RESOURCE_AMBER=2")
check("a luxury is not a strategic purchase", why, "buy_no_strategic")
reset()
ok, why = strategicOrder(7, 3, snonePlayer, 246, 600, "RESOURCE_BOGUS=5")
check("an unknown strategic is refused", why, "buy_unknown_item")
ok, why = strategicOrder(7, 3, snonePlayer, 246, 600, "RESOURCE_NITER=0")
check("an empty strategic block is refused", why, "buy_unknown_item")
reset()
local swar, swarPlayer = fixture({ theirPossible = { RESOURCE_NITER = 82 }, atWar = true })
ok, why = strategicOrder(7, 3, swarPlayer, 246, 600)
check("a rival at war sells no strategic", why, "buy_at_war")

-- The rival prices 40 Niter at 400 lump: under the ceiling, closed; a
-- larger block at that price closes too.
for _, case in ipairs({
	{ "a fair strategic price is accepted", 40 },
	{ "a larger strategic block is accepted", 45 },
}) do
	reset()
	local _, askPlayer = fixture({ theirPossible = { RESOURCE_NITER = 82 } })
	strategicOrder(7, 3, askPlayer, 252, 600)
	local got = fixture({ incoming = {
		{ kind = DealItemTypes.RESOURCES, from = 3, duration = 0, amount = case[2], valueType = 46 },
		{ kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 400 },
	} })
	onIncoming(3, 7, DealProposalAction.ADJUSTED)
	check(case[1], got.sends and got.sends[1][1], "accepted")
	check(case[1] .. " (ledger)", eventField(lastEvent("deal_closed"), "want"), "RESOURCES:46")
	check(case[1] .. " (settled)", trade.pending[3], nil)
end

-- A smaller block, a price over the ceiling, or anything of ours besides
-- gold: declined.
for _, case in ipairs({
	{ "a smaller strategic block is declined", 30, 300, nil },
	{ "a strategic price over the ceiling is declined", 40, 700, nil },
	{ "our resource slipped onto the strategic table is declined", 40, 300,
		{ kind = DealItemTypes.RESOURCES, from = 7, duration = 30, amount = 1, valueType = 3 } },
}) do
	reset()
	local _, askPlayer = fixture({ theirPossible = { RESOURCE_NITER = 82 } })
	strategicOrder(7, 3, askPlayer, 258, 600)
	local answer = {
		{ kind = DealItemTypes.RESOURCES, from = 3, duration = 0, amount = case[2], valueType = 46 },
		{ kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = case[3] },
	}
	if case[4] ~= nil then answer[#answer + 1] = case[4] end
	local declined = fixture({ incoming = answer })
	onIncoming(3, 7, DealProposalAction.ADJUSTED)
	check(case[1], declined.sends, nil)
	check(case[1] .. " (settled)", trade.pending[3], nil)
end

-- ─── the barter ───────────────────────────────────────────────────────────
-- `RESOURCE_X=N;RESOURCE_A=a,...`: their strategic, and OUR spares from our
-- side of the table the way the sell arm puts them there — a strategic as a
-- lump, a luxury for thirty turns and never its last copy — with Gold up to
-- the ceiling, which may be nothing.
reset()
local bart, bartPlayer = fixture({
	theirPossible = { RESOURCE_NITER = 82 },
	possible = { RESOURCE_AMBER = 2, RESOURCE_IRON = 30 },
	own = { RESOURCE_AMBER = 2, RESOURCE_IRON = 30 },
})
ok, why = strategicOrder(7, 3, bartPlayer, 264, 156, "RESOURCE_NITER=20;RESOURCE_AMBER=1,RESOURCE_IRON=10")
check("a barter ask is submitted", why, "buy_asked")
local mineAmber, mineIron, theirNiter = nil, nil, nil
for _, item in ipairs(bart.items) do
	if item.owner == 7 and item.valueType == 3 then mineAmber = item end
	if item.owner == 7 and item.valueType == 44 then mineIron = item end
	if item.owner == 3 and item.valueType == 46 then theirNiter = item end
end
check("their Niter is on the table", theirNiter and theirNiter.amount, 20)
check("our spare luxury copy goes from our side", mineAmber and mineAmber.amount, 1)
check("the luxury copy runs thirty turns", mineAmber and mineAmber.duration, 30)
check("our surplus strategic goes as a lump", mineIron and mineIron.duration, 0)
check("the strategic block is the one bartered", mineIron and mineIron.amount, 10)
check("the barter is remembered", trade.pending[3].gave and trade.pending[3].gave["RESOURCES:44"], 10)
check("the barter offer says what it gives", eventField(lastEvent("deal_offer"), "want"),
	"RESOURCE_NITER=20;RESOURCE_AMBER=1,RESOURCE_IRON=10")

-- Nothing but the barter: a ceiling of nothing is still an ask.
reset()
local _, freePlayer = fixture({
	theirPossible = { RESOURCE_NITER = 82 }, possible = { RESOURCE_IRON = 30 },
	own = { RESOURCE_IRON = 30 },
})
ok, why = strategicOrder(7, 3, freePlayer, 270, 0, "RESOURCE_NITER=20;RESOURCE_IRON=25")
check("a Gold-free barter is asked", why, "buy_asked")
ok, why = strategicOrder(7, 4, freePlayer, 270, 0)
check("a Gold-only ask with no ceiling is not", why, "buy_no_ceiling")

-- Never our last copy of a luxury: it stays home, and the ask it was priced
-- into does not go out short of it (game 351 sent 10 Oil for one Truffles
-- copy three times after its Gypsum stayed home; Kongo rejected each).
reset()
local last, lastPlayer = fixture({
	theirPossible = { RESOURCE_NITER = 82 },
	possible = { RESOURCE_AMBER = 1, RESOURCE_IRON = 30 },
	own = { RESOURCE_AMBER = 1, RESOURCE_IRON = 30 },
})
ok, why = strategicOrder(7, 3, lastPlayer, 276, 156, "RESOURCE_NITER=20;RESOURCE_AMBER=1,RESOURCE_IRON=10")
check("a barter short of its last luxury copy is refused", why, "barter_short")
check("the short barter sends nothing", last.sends, nil)
check("the short barter leaves nothing pending", trade.pending[3], nil)
check("the short barter starts the cooldown", trade.asked[3], 276)
check("the short barter clears the working deal", last.clearArgs and last.clearArgs[1], "outgoing")
reset()
local _, onlyLastPlayer = fixture({
	theirPossible = { RESOURCE_NITER = 82 }, possible = { RESOURCE_AMBER = 1 },
	own = { RESOURCE_AMBER = 1 },
})
ok, why = strategicOrder(7, 3, onlyLastPlayer, 282, 156, "RESOURCE_NITER=20;RESOURCE_AMBER=1")
check("a barter of nothing but the last copy is refused", why, "barter_short")
check("the refused barter starts the cooldown", trade.asked[3], 282)
check("the refused barter leaves nothing pending", trade.pending[3], nil)
-- An item off our table altogether is as short.
reset()
local _, offTablePlayer = fixture({
	theirPossible = { RESOURCE_NITER = 82 }, possible = { RESOURCE_IRON = 30 },
	own = { RESOURCE_IRON = 30 },
})
ok, why = strategicOrder(7, 3, offTablePlayer, 284, 156, "RESOURCE_NITER=20;RESOURCE_JADE=1,RESOURCE_IRON=10")
check("a barter item off our table refuses the ask", why, "barter_short")

-- The answer: our bartered items in no larger amount, Gold at or under the
-- ceiling, their Gold welcome; anything else of ours, or more of it, is not.
for _, case in ipairs({
	{ "a barter answered with no Gold is accepted", {}, "accepted" },
	{ "a barter topped up under the ceiling is accepted",
		{ { kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 100 } }, "accepted" },
	{ "a barter they sweeten with their Gold is accepted",
		{ { kind = DealItemTypes.GOLD, from = 3, duration = 0, amount = 30 } }, "accepted" },
	{ "a barter topped up over the ceiling is declined",
		{ { kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 200 } }, nil },
	{ "another item of ours on a barter is declined",
		{ { kind = DealItemTypes.RESOURCES, from = 7, duration = 30, amount = 1, valueType = 18 } }, nil },
	{ "more of a bartered strategic is declined",
		{ { kind = DealItemTypes.RESOURCES, from = 7, duration = 0, amount = 5, valueType = 44 } }, nil },
}) do
	reset()
	local _, askPlayer = fixture({
		theirPossible = { RESOURCE_NITER = 82 },
		possible = { RESOURCE_AMBER = 2, RESOURCE_IRON = 30 },
		own = { RESOURCE_AMBER = 2, RESOURCE_IRON = 30 },
	})
	strategicOrder(7, 3, askPlayer, 288, 156, "RESOURCE_NITER=20;RESOURCE_AMBER=1,RESOURCE_IRON=10")
	local answer = {
		{ kind = DealItemTypes.RESOURCES, from = 3, duration = 0, amount = 20, valueType = 46 },
		{ kind = DealItemTypes.RESOURCES, from = 7, duration = 30, amount = 1, valueType = 3 },
		{ kind = DealItemTypes.RESOURCES, from = 7, duration = 0, amount = 10, valueType = 44 },
	}
	for _, extra in ipairs(case[2]) do answer[#answer + 1] = extra end
	local answered = fixture({ incoming = answer })
	onIncoming(3, 7, DealProposalAction.ADJUSTED)
	check(case[1], answered.sends and answered.sends[1][1], case[3])
	check(case[1] .. " (settled)", trade.pending[3], nil)
end
end)()

-- ─── the luxury swap ────────────────────────────────────────────────────────
-- `LUXURY_ANY;RESOURCE_A=a,...` (`luxury-swap-asks`): a luxury we lack —
-- the copy the rival holds most of — against our SPARE copies from our side,
-- each for thirty turns and never a last copy, Gold up to the ceiling, which
-- may be nothing. The answer closes on their copy against our spares in no
-- larger amount; their Gold is welcome, anything else of ours is not.
;(function()
local function swapOrder(pid, subject, player, turn, ceiling, verb)
	return applyOrder(player, pid, {
		kind = "buy", subject = tostring(subject),
		verb = verb or "LUXURY_ANY;RESOURCE_TRUFFLES=1", x = ceiling, y = 0,
	}, turn)
end
local function swapFixture(own)
	return fixture({
		theirPossible = { RESOURCE_AMBER = 1, RESOURCE_JADE = 2 },
		possible = { RESOURCE_TRUFFLES = own },
		own = { RESOURCE_TRUFFLES = own },
	})
end

reset()
local swap, swapPlayer = swapFixture(2)
local ok, why = swapOrder(7, 3, swapPlayer, 300, 0)
check("a Gold-free luxury swap is asked", why, "buy_asked")
local theirs, ours = nil, nil
for _, item in ipairs(swap.items) do
	if item.owner == 3 then theirs = item end
	if item.owner == 7 then ours = item end
end
check("the swap asks the rival's spare copy", theirs and theirs.valueType, 18)
check("their copy runs thirty turns", theirs and theirs.duration, 30)
check("our spare copy goes from our side", ours and ours.valueType, 31)
check("one spare copy goes", ours and ours.amount, 1)
check("our spare runs thirty turns", ours and ours.duration, 30)
check("the swap is EQUALIZE", swap.sends and swap.sends[1][1], "equalize")
check("the swap wants their copy", trade.pending[3].want, "RESOURCES:18")
check("the swap remembers its spare", trade.pending[3].gave and trade.pending[3].gave["RESOURCES:31"], 1)
check("the swap is no strategic ask", trade.pending[3].strategic, nil)
check("the swap offer says both sides", eventField(lastEvent("deal_offer"), "want"),
	"RESOURCE_JADE;RESOURCE_TRUFFLES=1")

-- Our last copy never goes: the ask is refused before it is sent.
reset()
local last, lastPlayer = swapFixture(1)
ok, why = swapOrder(7, 3, lastPlayer, 306, 0)
check("a swap of our last copy is refused", why, "barter_short")
check("the refused swap sends nothing", last.sends, nil)
check("the refused swap leaves nothing pending", trade.pending[3], nil)
check("the refused swap starts the cooldown", trade.asked[3], 306)

-- A rival with nothing we lack: no swap.
reset()
local _, ownedPlayer = fixture({
	theirPossible = { RESOURCE_JADE = 2 }, possible = { RESOURCE_TRUFFLES = 2 },
	own = { RESOURCE_TRUFFLES = 2, RESOURCE_JADE = 1 },
})
ok, why = swapOrder(7, 3, ownedPlayer, 312, 0)
check("a swap with nothing we lack is refused", why, "buy_no_luxury")

for _, case in ipairs({
	{ "a swap answered copy for copy is accepted", 0, {}, "accepted" },
	{ "a swap topped up under the ceiling is accepted", 100,
		{ { kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 60 } }, "accepted" },
	{ "a swap they sweeten with their Gold is accepted", 0,
		{ { kind = DealItemTypes.GOLD, from = 3, duration = 30, amount = 2 } }, "accepted" },
	{ "a swap topped up over the ceiling is declined", 0,
		{ { kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 60 } }, nil },
	{ "another copy of ours on a swap is declined", 0,
		{ { kind = DealItemTypes.RESOURCES, from = 7, duration = 30, amount = 1, valueType = 3 } }, nil },
	{ "a second copy of their luxury on a swap is declined", 0,
		{ { kind = DealItemTypes.RESOURCES, from = 3, duration = 30, amount = 1, valueType = 3 } }, nil },
}) do
	reset()
	local _, askPlayer = swapFixture(3)
	swapOrder(7, 3, askPlayer, 318, case[2])
	local answer = {
		{ kind = DealItemTypes.RESOURCES, from = 3, duration = 30, amount = 1, valueType = 18 },
		{ kind = DealItemTypes.RESOURCES, from = 7, duration = 30, amount = 1, valueType = 31 },
	}
	for _, extra in ipairs(case[3]) do answer[#answer + 1] = extra end
	local answered = fixture({ incoming = answer })
	onIncoming(3, 7, DealProposalAction.ADJUSTED)
	check(case[1], answered.sends and answered.sends[1][1], case[4])
	check(case[1] .. " (settled)", trade.pending[3], nil)
end
-- A swap answered with no spare of ours is still the copy for nothing.
reset()
local _, freeAskPlayer = swapFixture(2)
swapOrder(7, 3, freeAskPlayer, 324, 0)
local free = fixture({ incoming = {
	{ kind = DealItemTypes.RESOURCES, from = 3, duration = 30, amount = 1, valueType = 18 },
} })
onIncoming(3, 7, DealProposalAction.ADJUSTED)
check("a swap they give for nothing is accepted", free.sends and free.sends[1][1], "accepted")
end)()

-- ─── wiring ─────────────────────────────────────────────────────────────────
local src = assert(io.open(here .. "/CivvisControlAgent.lua")):read("*a")
local sellAt = assert(src:find('if kind == "sell" then', 1, true))
local envoyAt = assert(src:find('if kind == "envoy" then', sellAt, true))
local sellArm = src:sub(sellAt, envoyAt - 1)
check("sell arm asks with EQUALIZE",
	sellArm:find('CivvisTrade.ask(pid, subject, "EQUALIZE", "sell", turn);', 1, true) ~= nil, true)
check("the ask helper sends EQUALIZE directly when sessions are off",
	src:find("DealManager.SendWorkingDeal(DealProposalAction[action], pid, subject);", 1, true) ~= nil, true)
check("the ask helper opens a MAKE_DEAL session otherwise",
	src:find('DiplomacyManager.RequestSession(pid, subject, "MAKE_DEAL");', 1, true) ~= nil, true)
check("sell arm never proposes blind",
	sellArm:find("DealProposalAction.PROPOSED", 1, true) == nil, true)
check("sell arm never opens a session",
	sellArm:find("DiplomacyManager.RequestSession", 1, true) == nil, true)
check("the handler is wired to the engine event",
	src:find("DiplomacyIncomingDeal = CivvisOnIncomingDeal,", 1, true) ~= nil, true)
check("the handler accepts with ACCEPTED",
	src:find("DealManager.SendWorkingDeal(DealProposalAction.ACCEPTED, pid, fromPlayer);", 1, true) ~= nil, true)
local buyAt = assert(src:find('if kind == "buy" then', 1, true))
check("the buy arm sits with the deal lanes", buyAt > sellAt and buyAt < envoyAt, true)
local buyArm = src:sub(buyAt, envoyAt - 1)
check("the buy arm reads the RIVAL's table for a luxury",
	buyArm:find("DealManager.GetPossibleDealItems(subject, pid, DealItemTypes.RESOURCES, deal);", 1, true) ~= nil, true)
-- Luxury EQUALIZE behavior is exercised above; strategic cash offers can
-- now use PROPOSED through this same helper (deal_session_test.lua).
check("the buy arm never proposes blind",
	buyArm:find("DealProposalAction.PROPOSED", 1, true) == nil, true)
check("the export carries the received-borders fact",
	src:find("diplomacy:HasOpenBordersFrom(otherId);", 1, true) ~= nil, true)

-- The last copy of a luxury is never sold: each distinct luxury gives four
-- cities an Amenity, and run civvis-20260829T040540Z sold its only Mercury
-- three times because the planner counted a suzerain's copy. The host's own
-- count decides; a second copy is surplus and still sells.
reset()
resourceRows.RESOURCE_SILK.ResourceClassType = "RESOURCECLASS_LUXURY"
local sole, solePlayer = fixture({ possible = { RESOURCE_SILK = 5 } })
solePlayer.GetResources = function()
	return { GetResourceAmount = function() return 1 end }
end
ok, why = sellOrder(7, 3, solePlayer, 70, "RESOURCE_SILK=1", 30)
check("the last copy of a luxury is refused", ok, false)
check("the last copy is named", why, "sole_copy:RESOURCE_SILK")
check("the last copy sends nothing", sole.sends, nil)
check("the last copy leaves no pending ask", trade.pending[3], nil)
reset()
local spare, sparePlayer = fixture({ possible = { RESOURCE_SILK = 5 } })
sparePlayer.GetResources = function()
	return { GetResourceAmount = function() return 2 end }
end
ok, why = sellOrder(7, 3, sparePlayer, 70, "RESOURCE_SILK=1", 30)
check("a second copy still sells", ok, true)
check("a second copy is asked", why, "sell_asked")
resourceRows.RESOURCE_SILK.ResourceClassType = nil

-- ─── our captured Spies ─────────────────────────────────────────────────────
-- The exporter counts the CAPTIVE items on the captor's side of the table;
-- `buy CAPTIVE` asks for the first it would let go, EQUALIZE, and the answer
-- closes only with exactly that captive against our gold within the ceiling.
-- A function, not a `do` block: the main chunk is at Lua 5.1's 200 locals.
;(function()
	local ok, why
	local captivesHeld = rawget(_G, "CivvisCaptivesHeld")
	check("the captive count is exported", type(captivesHeld), "function")
	fixture({ captives = { 901, 902 } })
	check("two captives are counted", captivesHeld(7, 3), 2)
	fixture({ captivesNil = true })
	check("no captive list reads zero", captivesHeld(7, 3), 0)
	fixture({ noWorkingDeal = true })
	check("an unreadable deal is unknown", captivesHeld(7, 3), nil)

	reset()
	local ransom, ransomPlayer = fixture({ captives = { 901, 902 }, captiveInvalid = 901 })
	ok, why = applyOrder(ransomPlayer, 7, {
		kind = "buy", subject = "3", verb = "CAPTIVE", x = 150, y = 0,
	}, 140)
	check("the ransom ask is submitted", ok, true)
	local captiveItem = itemOfKind(ransom, DealItemTypes.CAPTIVE)
	check("the captive is THEIRS to return", captiveItem and captiveItem.owner, 3)
	check("the first captive they would let go", captiveItem and captiveItem.valueType, 902)
	check("the ransom ask is EQUALIZE", ransom.sends and ransom.sends[1][1], "equalize")
	check("the pending ransom keeps the ceiling", trade.pending[3] and trade.pending[3].ceiling, 150)
	check("the pending ransom wants that captive", trade.pending[3] and trade.pending[3].want, "CAPTIVE:902")
	local freed = fixture({ incoming = {
		{ kind = DealItemTypes.CAPTIVE, from = 3, duration = 0, valueType = 902 },
		{ kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 120 },
	} })
	onIncoming(3, 7, DealProposalAction.ADJUSTED)
	check("a ransom within the ceiling is accepted", freed.sends and freed.sends[1][1], "accepted")
	check("the answer settles the ransom", trade.pending[3], nil)

	reset()
	local dearAsk, dearAskPlayer = fixture({ captives = { 902 } })
	applyOrder(dearAskPlayer, 7, { kind = "buy", subject = "3", verb = "CAPTIVE", x = 150, y = 0 }, 150)
	local dear = fixture({ incoming = {
		{ kind = DealItemTypes.CAPTIVE, from = 3, duration = 0, valueType = 902 },
		{ kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 400 },
	} })
	onIncoming(3, 7, DealProposalAction.ADJUSTED)
	check("a ransom above the ceiling is declined", dear.sends, nil)

	reset()
	local swapAsk, swapAskPlayer = fixture({ captives = { 902 } })
	applyOrder(swapAskPlayer, 7, { kind = "buy", subject = "3", verb = "CAPTIVE", x = 150, y = 0 }, 160)
	local swapped = fixture({ incoming = {
		{ kind = DealItemTypes.CAPTIVE, from = 3, duration = 0, valueType = 999 },
		{ kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 50 },
	} })
	onIncoming(3, 7, DealProposalAction.ADJUSTED)
	check("another captive than the one asked is declined", swapped.sends, nil)

	reset()
	local none, nonePlayer = fixture({ captives = {} })
	ok, why = applyOrder(nonePlayer, 7, { kind = "buy", subject = "3", verb = "CAPTIVE", x = 150, y = 0 }, 170)
	check("no captive to ask for is named", why, "buy_no_captive")

	-- `captives-come-home-2`: `CAPTIVE;FAVOR=n` puts our Favor on the table
	-- beside the captive; the answer may take no more Favor than offered.
	reset()
	local favored, favoredPlayer = fixture({ captives = { 902 } })
	ok, why = applyOrder(favoredPlayer, 7, {
		kind = "buy", subject = "3", verb = "CAPTIVE;FAVOR=80", x = 120, y = 0,
	}, 180)
	check("the Favor ransom is submitted", ok, true)
	local favorItem = itemOfKind(favored, DealItemTypes.FAVOR)
	check("the Favor is OURS to give", favorItem and favorItem.owner, 7)
	check("the Favor offered", favorItem and favorItem.amount, 80)
	check("the Favor is a lump", favorItem and favorItem.duration, 0)
	check("the pending ransom remembers the Favor", trade.pending[3] and trade.pending[3].gave
		and trade.pending[3].gave.FAVOR, 80)
	local takesLess = fixture({ incoming = {
		{ kind = DealItemTypes.CAPTIVE, from = 3, duration = 0, valueType = 902 },
		{ kind = DealItemTypes.FAVOR, from = 7, duration = 0, amount = 70 },
		{ kind = DealItemTypes.GOLD, from = 7, duration = 0, amount = 40 },
	} })
	onIncoming(3, 7, DealProposalAction.ADJUSTED)
	check("an answer within the Favor and the ceiling is accepted",
		takesLess.sends and takesLess.sends[1][1], "accepted")

	reset()
	local greedyAsk, greedyAskPlayer = fixture({ captives = { 902 } })
	applyOrder(greedyAskPlayer, 7, { kind = "buy", subject = "3", verb = "CAPTIVE;FAVOR=80", x = 120, y = 0 }, 185)
	local greedy = fixture({ incoming = {
		{ kind = DealItemTypes.CAPTIVE, from = 3, duration = 0, valueType = 902 },
		{ kind = DealItemTypes.FAVOR, from = 7, duration = 0, amount = 120 },
	} })
	onIncoming(3, 7, DealProposalAction.ADJUSTED)
	check("more Favor than offered is declined", greedy.sends, nil)
end)()

;(function()
	local originalSurvey = CivvisGreatWorks.survey
	local slots = { { accepts = { GREATWORKOBJECT_WRITING = true } } }
	CivvisGreatWorks.survey = function() return { slots = slots } end
	local function askWork(gptCap, goldCap, total)
		reset()
		local state, player = fixture({ possibleWorks = {
			{ ForTypeDescriptionID = 61 }, -- not an actual work instance
			{ ForType = 8000, ForTypeDescriptionID = 62 }, -- no Music slot
			{ ForType = 8001, ForTypeDescriptionID = 61, IsValid = false },
			{ ForType = 4009, ForTypeDescriptionID = 61 },
		} })
		local ok, why = applyOrder(player, 7,
			{ kind = "buy", subject = "3",
                verb = gptCap ~= nil and ("GREATWORK_ANY;GPT_CAP=" .. tostring(gptCap)) or "GREATWORK_ANY",
                x = total or 300, y = goldCap or 0 }, 200)
		check("work purchase is submitted", ok, true)
		check("work purchase asks for a price", why, "buy_asked")
		return state
	end
	local ask = askWork()
	local item = itemOfKind(ask, DealItemTypes.GREATWORK)
	check("work catalogue reads the rival's inventory", table.concat(ask.possibleArgs, ":"), "3:7")
	check("purchased work belongs to rival", item and item.owner, 3)
	check("purchase uses the compatible valid instance", item and item.valueType, 4009)
	check("purchase uses the corresponding description subtype", item and item.subType, 61)
	check("work has no invented amount", item and item.amount, nil)
	check("purchase registers exact work instance", trade.pending[3].want, "GREATWORK:4009")
	check("purchase uses EQUALIZE", ask.sends and ask.sends[1][1], DealProposalAction.EQUALIZE)

	local fair = fixture({ incoming = {
		{ kind = DealItemTypes.GREATWORK, from = 3, valueType = 4009 },
		{ kind = DealItemTypes.GOLD, from = 7, amount = 250 },
	} })
	onIncoming(3, 7, DealProposalAction.ADJUSTED)
	check("exact purchased work within ceiling is accepted", fair.sends and fair.sends[1][1], DealProposalAction.ACCEPTED)

	askWork()
	local overpriced = fixture({ incoming = {
		{ kind = DealItemTypes.GREATWORK, from = 3, valueType = 4009 },
		{ kind = DealItemTypes.GOLD, from = 7, amount = 50 },
		{ kind = DealItemTypes.GOLD, from = 7, duration = 30, amount = 11 },
	} })
	onIncoming(3, 7, DealProposalAction.ADJUSTED)
	check("work purchase includes ongoing Gold in ceiling", overpriced.sends, nil)

	askWork()
	local swapped = fixture({ incoming = {
		{ kind = DealItemTypes.GREATWORK, from = 3, valueType = 4010 },
		{ kind = DealItemTypes.GOLD, from = 7, amount = 100 },
	} })
	onIncoming(3, 7, DealProposalAction.ADJUSTED)
	check("a substituted work instance is rejected", swapped.sends, nil)

	askWork()
	local collateral = fixture({ incoming = {
		{ kind = DealItemTypes.GREATWORK, from = 3, valueType = 4009 },
		{ kind = DealItemTypes.GOLD, from = 7, amount = 100 },
		{ kind = DealItemTypes.FAVOR, from = 7, amount = 50 },
	} })
	onIncoming(3, 7, DealProposalAction.ADJUSTED)
	check("work purchase does not give away unoffered assets", collateral.sends, nil)


    askWork(20, 227, 500)
    check("financed work remembers its cash cap", trade.pending[3].gold_cap, 227)
    check("financed work remembers its GPT cap", trade.pending[3].gpt_cap, 20)
    local financed = fixture({ incoming = {
        { kind = DealItemTypes.GREATWORK, from = 3, valueType = 4009 },
        { kind = DealItemTypes.GOLD, from = 7, amount = 105 },
        { kind = DealItemTypes.GOLD, from = 7, duration = 30, amount = 12 },
    } })
    onIncoming(3, 7, DealProposalAction.ADJUSTED)
    check("a financed quote need not fit wholly in the cash cap", financed.sends and financed.sends[1][1], DealProposalAction.ACCEPTED)

    askWork(20, 0, 500)
    local incomeOnly = fixture({ incoming = {
        { kind = DealItemTypes.GREATWORK, from = 3, valueType = 4009 },
        { kind = DealItemTypes.GOLD, from = 7, duration = 30, amount = 10 },
    } })
    onIncoming(3, 7, DealProposalAction.ADJUSTED)
    check("an explicit zero cash cap permits a GPT-only quote", incomeOnly.sends and incomeOnly.sends[1][1], DealProposalAction.ACCEPTED)
    askWork(20, 0, 500)
    local oneCoin = fixture({ incoming = {
        { kind = DealItemTypes.GREATWORK, from = 3, valueType = 4009 },
        { kind = DealItemTypes.GOLD, from = 7, amount = 1 },
    } })
    onIncoming(3, 7, DealProposalAction.ADJUSTED)
    check("a zero cash cap cannot leak even one Gold", oneCoin.sends, nil)

    for name, spec in pairs({
        cash = { cash = 228, gpt = 0, gptCap = 20 },
        income = { cash = 0, gpt = 11, gptCap = 10 },
        total = { cash = 200, gpt = 13, gptCap = 20 },
    }) do
        askWork(spec.gptCap, 227, 500)
        local tooMuch = fixture({ incoming = {
            { kind = DealItemTypes.GREATWORK, from = 3, valueType = 4009 },
            { kind = DealItemTypes.GOLD, from = 7, amount = spec.cash },
            { kind = DealItemTypes.GOLD, from = 7, duration = 30, amount = spec.gpt },
        } })
        onIncoming(3, 7, DealProposalAction.ADJUSTED)
        check(name .. " limit independently blocks acceptance", tooMuch.sends, nil)
        check(name .. " limit is visible in the response", eventField(lastEvent("deal_response"), "within_budget"), "false")
    end

    reset()
    local malformed, malformedPlayer = fixture({ possibleWorks = { { ForType = 4009, ForTypeDescriptionID = 61 } } })
    local valid, badReason = applyOrder(malformedPlayer, 7,
        { kind = "buy", subject = "3", verb = "GREATWORK_ANY;GPT_CAP=20", x = 500, y = 501 }, 200)
    check("malformed component limits are rejected", valid, false)
    check("malformed limits are named", badReason, "buy_invalid_budget")
    check("malformed limits do not send a deal", malformed.sends, nil)
	reset()
	slots = {}
	local full, fullPlayer = fixture({ possibleWorks = { { ForType = 4009, ForTypeDescriptionID = 61 } } })
	local ok, why = applyOrder(fullPlayer, 7,
		{ kind = "buy", subject = "3", verb = "GREATWORK_ANY", x = 300, y = 0 }, 200)
	check("no room means no work request", ok, false)
	check("no room is explained", why, "buy_no_great_work")
	check("no room submits no deal", full.sends, nil)
	CivvisGreatWorks.survey = originalSurvey
end)()

-- civvis-20261223T052403Z turn 82. A friendship and a purchase were
-- both accepted for leader 3. Only the friendship reached the screen.
;(function()
	local cfg = CivvisControlConfig
	local turn, now, active, screens, player, state, opts, localPlayer
	local function setup()
		reset()
		turn, now, active, screens, localPlayer = (turn or 210) + 10, 3, true, {}, 7
		cfg.CivvisDecides, cfg.DealSessions, cfg.DealAskOnTick, cfg.Hotseat = true, true, true, false
		cfg.DealAnswerHoldSeconds = nil
		trade.sessions, trade.visits, trade.disabled, trade.waitingForVisit = {}, {}, false, false
		opts = { theirPossible = { RESOURCE_AMBER = 1 }, possible = { RESOURCE_DYES = 2 } }
		state, player = fixture(opts)
		player.IsTurnActive = function() return active end
		player.GetTreasury = function() return { GetGoldBalance = function() return 200 end } end
		Players[7] = player
		Game.GetLocalPlayer = function() return localPlayer end
		Game.GetCurrentGameTurn = function() return turn end
		CivvisClock.now = function() return now end
		DiplomacyManager.GetKeyName = function(k) return k end
		DiplomacyManager.RequestSession = function(pid, other, statement)
			screens[#screens + 1] = other .. ":" .. statement
		end
	end
	local function begin(kind, other)
		local verb = kind == "friendship" and "DECLARE_FRIEND" or "DIPLOMATIC_DELEGATION"
		local ok, why = applyOrder(player, 7, {kind = kind, subject = other or 3, verb = verb}, turn)
		check("the visit was sent " .. tostring(why), ok, true)
	end
	local function shown(statement, id, other)
		CivvisOnDiplomacyStatement(other or 3, 7, { SessionID = id, StatementType = statement, Initiator = 7 })
	end
	setup()
	begin("friendship")
	local ok, why = luxuryOrder(7, 3, player, turn, 200)
	check("the purchase waits for the friendship", why, "trade_after_visit")
	local _, repeatWhy = luxuryOrder(7, 3, player, turn, 500)
	check("a repeat cannot replace the price", repeatWhy, "buy_pending")
	check("the visit has the only session", #screens, 1)
	check("no working deal before the visit finishes", #state.items, 0)
	check("no offer to expire", trade.pending[3], nil)
	check("a queued purchase holds the turn", trade.holdsEndTurn(turn), true)
	shown("DECLARE_FRIEND", 11, 2)
	CivvisOnDealSessionClosed(11)
	-- Civ VI can reuse the session ID as soon as a leader speaks again.
	CivvisOnDiplomacyStatement(3, 7, { SessionID = 15, StatementType = "DECLARE_FRIEND", Initiator = 3 })
	CivvisOnDealSessionClosed(15)
	trade.askDeferred()
	check("their visit does not finish ours", #screens, 1)
	shown("DECLARE_FRIEND", 15)
	CivvisOnDealSessionClosed(12)
	trade.askDeferred()
	check("no other session releases it", #screens, 1)
	CivvisOnDealSessionClosed(15)
	check("no nested request in the close callback", #screens, 1)
	now = now + 0.1
	trade.askDeferred()
	trade.askDeferred()
	check("a single purchase on the tick", table.concat(screens, ","), "3:DECLARE_FRIEND,3:MAKE_DEAL")
	check("the price survived the wait", trade.pending[3] and trade.pending[3].ceiling, 200)
	check("wait for MAKE_DEAL to send", state.sends, nil)
	shown("MAKE_DEAL", 16)
	check("the screen puts the question once", state.sends and #state.sends, 1)

	setup()
	cfg.DealSessions = "trade"
	begin("delegation")
	shown("DIPLOMATIC_DELEGATION", 30)
	ok, why = sellOrder(7, 3, player, turn, "RESOURCE_DYES=1", 40)
	check("a live delegation holds the sale too", why, "trade_after_visit")
	check("no second session for the ambassador", #screens, 1)
	CivvisOnDealSessionClosed(30)
	trade.askDeferred()
	check("the sale opens after the mission", screens[2], "3:MAKE_DEAL")

	setup()
	begin("friendship")
	luxuryOrder(7, 3, player, turn, 200)
	shown("DECLARE_FRIEND", 19)
	now = now + 2
	CivvisOnDealSessionClosed(19)
	trade.askDeferred()
	now = now + 1.1
	check("the visit and the trade share one opening window", trade.holdsEndTurn(turn), false)
	setup()
	cfg.DealAnswerHoldSeconds = 1
	begin("delegation")
	luxuryOrder(7, 3, player, turn, 200)
	now = now + 1.1
	check("the seat may have a shorter opening window", trade.holdsEndTurn(turn), false)
	setup()
	begin("friendship")
	luxuryOrder(7, 3, player, turn, 200)
	for i = 1, 800 do trade.askDeferred() end
	check("a stopped UI clock cannot pin the turn", trade.holdsEndTurn(turn), false)
	setup()
	local request = DiplomacyManager.RequestSession
	DiplomacyManager.RequestSession = function(pid, other, statement)
		request(pid, other, statement)
		if statement == "DECLARE_FRIEND" then
			shown(statement, 22)
			CivvisOnDealSessionClosed(22)
		end
	end
	begin("friendship")
	luxuryOrder(7, 3, player, turn, 200)
	trade.askDeferred()
	check("a synchronous reply has already cleared the screen", screens[2], "3:MAKE_DEAL")
	setup()
	DiplomacyManager.RequestSession = function() error("visitor not available") end
	local sent = applyOrder(player, 7, {kind = "friendship", subject = 3, verb = "DECLARE_FRIEND"}, turn)
	check("a throwing visit is refused", sent, false)
	DiplomacyManager.RequestSession = function(pid, other, statement) screens[1] = statement end
	luxuryOrder(7, 3, player, turn, 200)
	trade.askDeferred()
	check("no wait for a failed visit", screens[1], "MAKE_DEAL")

	for _, change in ipairs({"war", "later", "inactive", "another seat", "overdue", "already own",
			"sessions off", "disabled", "manual", "tick off", "clock reversed", "clock missing"}) do
		setup()
		begin("friendship")
		luxuryOrder(7, 3, player, turn, 200)
		shown("DECLARE_FRIEND", 21)
		if change == "war" then opts.atWar = true
		elseif change == "later" then turn = turn + 1
		elseif change == "inactive" then active = false
		elseif change == "another seat" then localPlayer = 0
		elseif change == "overdue" then now = now + 4
		elseif change == "sessions off" then cfg.DealSessions = false
		elseif change == "disabled" then trade.disabled = true
		elseif change == "manual" then cfg.CivvisDecides = false
		elseif change == "tick off" then cfg.DealAskOnTick = false
		elseif change == "clock reversed" then now = 0
		elseif change == "clock missing" then now = nil
		else opts.own = { RESOURCE_AMBER = 1 } end
		CivvisOnDealSessionClosed(21)
		trade.askDeferred()
		check("drop a stale ask: " .. change, #screens, 1)
		check("never switch a queued item to direct send: " .. change, state.sends, nil)
		check("the turn is free: " .. change, trade.holdsEndTurn(turn), false)
	end
	setup()
	begin("friendship")
	luxuryOrder(7, 3, player, turn, 200)
	now = now + 4
	check("a missing close never holds the turn for good", trade.holdsEndTurn(turn), false)
	shown("DECLARE_FRIEND", 22)
	CivvisOnDealSessionClosed(22)
	trade.askDeferred()
	check("a late acknowledgement cannot restart the order", #screens, 1)
	setup()
	begin("friendship", 2)
	luxuryOrder(7, 3, player, turn, 200)
	-- Live civvis-t11-20270102T021627Z t135: a delegation to 3 and a purchase
	-- from 2 in one batch. The purchase kept the delegation's screen up for 4 s
	-- and was never put: lost on 264 of 524 such turns, 17 of 3,709 others.
	check("another leader waits for the visit as well", screens[2], nil)
	trade.askDeferred()
	check("…on the tick too while it is up", screens[2], nil)
	check("…and holds the turn", trade.holdsEndTurn(turn), true)
	shown("DECLARE_FRIEND", 23, 2)
	CivvisOnDealSessionClosed(23)
	check("no request from inside the close", screens[2], nil)
	trade.askDeferred()
	check("its talk opens once the visit has closed", screens[2], "3:MAKE_DEAL")
	setup()
	begin("friendship", 2)
	luxuryOrder(7, 3, player, turn, 200)
	now = now + 1.9
	trade.askDeferred()
	check("a visit that never closes is waited for", screens[2], nil)
	now = now + 0.2
	trade.askDeferred()
	check("…for two seconds", screens[2], "3:MAKE_DEAL")
	now = now + 2.5
	check("its talk then has its own three seconds", trade.holdsEndTurn(turn), true)
	setup()
	luxuryOrder(7, 3, player, turn, 200)
	check("no talk opens while the orders are being given", screens[1], nil)
	begin("delegation", 2)
	trade.askDeferred()
	check("a visit ordered after the deal goes first", table.concat(screens, ","), "2:DIPLOMATIC_DELEGATION")
	shown("DIPLOMATIC_DELEGATION", 24, 2)
	CivvisOnDealSessionClosed(24)
	trade.askDeferred()
	check("…and the deal follows it", screens[2], "3:MAKE_DEAL")
	setup()
	cfg.DealTalksInLine = false
	begin("friendship", 2)
	luxuryOrder(7, 3, player, turn, 200)
	check("the switch asks at once as before", screens[2], "3:MAKE_DEAL")
	cfg.DealTalksInLine = nil
	for _, key in ipairs({"Hotseat", "CivvisDecides", "DealAskOnTick"}) do
		setup()
		cfg[key] = not cfg[key]
		begin("friendship")
		local _, detail = luxuryOrder(7, 3, player, turn, 200)
		if key == "Hotseat" then check("a human seat stays protected", detail, "deal_human_seat")
		else check("other modes stay in order " .. key, screens[2], "3:MAKE_DEAL") end
	end
	setup()
	cfg.DealSessions = false
	begin("friendship")
	luxuryOrder(7, 3, player, turn, 200)
	check("direct sales and purchases need no screen", state.sends and #state.sends, 1)

	setup()
	local reported = CivvisApplyOrders(player, 7, turn, {
		{kind = "friendship", subject = "3", verb = "DECLARE_FRIEND"},
		{kind = "buy", subject = "3", verb = "LUXURY_ANY", x = 200, y = 0},
	})
	check("the visit alone was applied", reported, 1)
	check("the trade stays out of the applied rate", eventField(lastEvent("orders"), "seen"), "1")
	check("the trade counts as deferred", eventField(lastEvent("orders"), "deferred"), "1")
end)()

if failures > 0 then
	realPrint(string.format("\n%d check(s) failed", failures))
	os.exit(1)
end

realPrint("\nall surplus-sale checks passed")
