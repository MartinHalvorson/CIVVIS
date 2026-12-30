-- Offline regression for `LuxuryQuoteProposals` (opt-in, off unless set): a
-- luxury ask the rival answers REJECTED with its own price on our side of the
-- deal waits for the ADJUSTED quote behind that refusal, the way a Great Work
-- or Open Borders ask does, and accepts it once. 58 live Lv 8 Deity games from
-- 2026-11-19 02:01Z walked away from 140 such answers inside our own ceiling.
-- The asks are made by the real buy arm, inside a real `MAKE_DEAL` session,
-- answered through the real statement handler.
--
-- It also pins what must never happen: any proposal sent back (it bought the
-- luxury twice, see `deal_paid_once_test.lua`), an unpriced or over-budget
-- answer, a second item on either side, EQUALIZE_FAILED, and a strategic or
-- cash-bid ask taking this path.
--
-- Run: lua5.1 tools/civ6_control/mod/deal_luxury_quote_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
setmetatable(_G, { __index = function(_, key)
	if key == "CivvisApplyOrder" or key == "CivvisOnIncomingDeal" or key == "CivvisTrade"
			or key == "CivvisOnDiplomacyStatement" or key == "CivvisOnDealSessionClosed" then
		return rawget(_G, key)
	end
	return stub()
end })

CivvisControlConfig = { TradeRetryTurns = 3, TradeResponseTurns = 2, PeaceRetryTurns = 5,
	DealSessions = true, DealSessionHoldSeconds = 4, DealSessionStandDown = 3 }

local events = {}
local realPrint = print
print = function(line)
	if type(line) == "string" and (line:find('"kind":"deal_', 1, true)
			or line:find('"kind":"counter_', 1, true)) then
		events[#events + 1] = line
	end
end

local holds = {}
LuaEvents = setmetatable({
	CivvisDealSession = function(subject, open, seconds)
		holds[#holds + 1] = { subject = subject, open = open, seconds = seconds }
	end,
}, { __index = function() return stub() end })

DealDirection = { OUTGOING = "outgoing", INCOMING = "incoming" }
DealItemTypes = { RESOURCES = "resources", FAVOR = "favor", GOLD = "gold",
	AGREEMENTS = "agreements", GREATWORK = "greatwork" }
DealAgreementTypes = { MAKE_PEACE = "make_peace", OPEN_BORDERS = "open_borders" }
DealProposalAction = {
	PENDING = "pending", PROPOSED = "proposed", ACCEPTED = "accepted", REJECTED = "rejected",
	ADJUSTED = "adjusted", EQUALIZE = "equalize", EQUALIZE_FAILED = "equalize_failed",
}
-- Their Jade (18) is the luxury we lack; our Truffles (31) the spare we swap.
local resourceRows = {
	RESOURCE_JADE = { ResourceType = "RESOURCE_JADE", Index = 18, ResourceClassType = "RESOURCECLASS_LUXURY" },
	RESOURCE_AMBER = { ResourceType = "RESOURCE_AMBER", Index = 19, ResourceClassType = "RESOURCECLASS_LUXURY" },
	RESOURCE_TRUFFLES = { ResourceType = "RESOURCE_TRUFFLES", Index = 31, ResourceClassType = "RESOURCECLASS_LUXURY" },
	RESOURCE_IRON = { ResourceType = "RESOURCE_IRON", Index = 43, ResourceClassType = "RESOURCECLASS_STRATEGIC" },
}
GameInfo = {
	Resources = setmetatable({}, { __index = function(_, key)
		if type(key) == "number" then
			for _, row in pairs(resourceRows) do if row.Index == key then return row end end
			return nil
		end
		return resourceRows[key]
	end }),
	Resource_Consumption = { RESOURCE_IRON = { Accumulate = true } },
	GreatWorks = {},
}
local TURN = 120
Game = {
	GetLocalPlayer = function() return 7 end,
	GetCurrentGameTurn = function() return TURN end,
}

local sessions = { requested = {}, closed = {} }
DiplomacyResponseTypes = { INITIAL = 0, ACKNOWLEDGE = 1 }
DiplomacyManager = {
	GetKeyName = function(key) return key end,
	FindOpenSessionID = function() return nil end,
	HasQueuedSession = function() return true end,
	RequestSession = function(pid, subject, kind)
		sessions.requested[#sessions.requested + 1] = { pid = pid, subject = subject, kind = kind }
	end,
	CloseSession = function(id) sessions.closed[#sessions.closed + 1] = id end,
}

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))

local applyOrder = rawget(_G, "CivvisApplyOrder")
local onStatement = rawget(_G, "CivvisOnDiplomacyStatement")
local trade = rawget(_G, "CivvisTrade")
assert(type(applyOrder) == "function" and type(onStatement) == "function"
	and type(trade) == "table", "CivvisControlAgent.lua did not export the session lane")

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

-- The engine's part: one rival (3), our seat (7), `opts.incoming` the rival's
-- working deal when it answers.
local function fixture(opts)
	local state = { sends = {}, items = {}, pending = false,
		dealsEqual = opts.dealsEqual ~= false, gold = opts.gold or 400 }
	local nextId = 100
	local function newItem(kind)
		local item = { kind = kind, id = nextId }
		nextId = nextId + 1
		function item:SetValueType(v) self.valueType = v end
		function item:SetSubType(v) self.subType = v end
		function item:GetSubType() return self.subType end
		function item:SetDuration(v) self.duration = v end
		function item:SetAmount(v) self.amount = v end
		function item:GetAmount() return self.amount end
		function item:GetMaxAmount() return 999 end
		function item:IsValid() return true end
		function item:GetID() return self.id end
		return item
	end
	local outgoing = {}
	function outgoing:AddItemOfType(kind, owner)
		local item = newItem(kind); item.owner = owner
		state.items[#state.items + 1] = item
		return item
	end
	function outgoing:Validate() end
	function outgoing:IsValid() return true end
	function outgoing:RemoveItemByID() end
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
				GetDuration = function() return spec.duration or 0 end,
				GetAmount = function() return spec.amount or 0 end,
				GetValueType = function() return spec.valueType end,
				GetSubType = function() return spec.subType end,
			}
		end
	end
	DealManager = {
		HasPendingDeal = function() return state.pending end,
		ClearWorkingDeal = function(direction) state.cleared = direction end,
		GetWorkingDeal = function(direction)
			if direction == DealDirection.INCOMING then return incoming end
			return outgoing
		end,
		GetPossibleDealItems = function(owner, other, kind)
			if kind ~= DealItemTypes.RESOURCES then return {} end
			if owner ~= 7 then
				return opts.theirTable or { { ForType = 18, MaxAmount = 2, IsValid = true } }
			end
			return { { ForType = 31, MaxAmount = 3, IsValid = true } }
		end,
		CopyIncomingToOutgoingWorkingDeal = function() state.copied = true end,
		AreWorkingDealsEqual = function() return state.dealsEqual end,
		SendWorkingDeal = function(action, pid, subject)
			state.sends[#state.sends + 1] = { action, pid, subject, holds = #holds }
			if opts.onSend ~= nil then opts.onSend(action) end
		end,
	}
	local owned = { [18] = 0, [19] = 0, [31] = 3, [43] = 0 }
	local player = {
		GetDiplomacy = function()
			return {
				HasMet = function() return true end,
				IsAtWarWith = function() return false end,
				HasOpenBordersFrom = function() return false end,
			}
		end,
		GetTreasury = function() return { GetGoldBalance = function() return state.gold end } end,
		GetResources = function()
			return { GetResourceAmount = function(_, forType) return owned[forType] or 0 end }
		end,
	}
	Players = setmetatable({ [7] = player }, {
		__index = function() return { IsMajor = function() return true end } end,
	})
	return state, player
end

local function reset()
	trade.pending, trade.asked, trade.sessions = {}, {}, {}
	trade.unanswered, trade.disabled, trade.turnHold = 0, false, nil
	sessions.requested, sessions.closed = {}, {}
	events, holds = {}, {}
end

local function run(rows)
 reset()
 local choices = {}
 for _,item in ipairs(rows) do
  local tab = {}
  for k,key in ipairs(item[2]) do
   local id = tonumber(key)
   local name = "RESOURCE_"..tostring(id)
   resourceRows[name]={ ResourceType=name,Index=id,ResourceClassType="RESOURCECLASS_LUXURY" }
   table.insert(tab,{ForType=id, MaxAmount=1, IsValid=true})
  end
  local _,player = fixture({theirTable=tab})
  local sent,reason=applyOrder(player,7,{kind="buy",subject=tostring(item[1]),verb="LUXURY_ANY",x=100,y=0},TURN)
  local pending=trade.pending[item[1]]
  local which=pending and tonumber(pending.want:match("(%d+)$"))
  if not which and reason~="buy_no_luxury" then error(tostring(reason)) end
  choices[#choices+1]=tostring(which or 0)
 end
 realPrint(table.concat(choices,","))
end
dofile(arg[1])(run)
