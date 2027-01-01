-- Regression for a partial asynchronous policy-deck transaction.
--
-- The host can return successfully from RequestPolicyChanges while retaining
-- one old card and dropping one newly requested card. The next turn must make
-- one targeted repair, and same-turn re-plans must not submit a second racing
-- transaction.
--
-- Run: lua5.1 tools/civ6_control/mod/policy_deck_repair_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."
local realPrint = print

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end

local EXPORTS = { CivvisApplyOrder = true }
local LOG = {}
Automation = { Log = function(line) LOG[#LOG + 1] = line end }
CivvisControlConfig = { RunTag = "policy-deck-repair-test" }

-- The policy arm only needs these real database rows. Keep both name and Index
-- lookup because the shipped agent resolves the order by name and reads the
-- host's active card by numeric policy index.
local policyRows = {
	POLICY_CONSCRIPTION = {
		PolicyType = "POLICY_CONSCRIPTION", Index = 10, Hash = 110,
		GovernmentSlotType = "SLOT_MILITARY",
	},
	POLICY_INTEGRATED_SPACE_CELL = {
		PolicyType = "POLICY_INTEGRATED_SPACE_CELL", Index = 1, Hash = 101,
		GovernmentSlotType = "SLOT_MILITARY",
	},
	POLICY_LEVEE_EN_MASSE = {
		PolicyType = "POLICY_LEVEE_EN_MASSE", Index = 2, Hash = 102,
		GovernmentSlotType = "SLOT_MILITARY",
	},
	POLICY_LIGHTNING_WARFARE = {
		PolicyType = "POLICY_LIGHTNING_WARFARE", Index = 3, Hash = 103,
		GovernmentSlotType = "SLOT_MILITARY",
	},
	POLICY_FIVE_YEAR_PLAN = {
		PolicyType = "POLICY_FIVE_YEAR_PLAN", Index = 4, Hash = 104,
		GovernmentSlotType = "SLOT_ECONOMIC",
	},
	POLICY_NEW_DEAL = {
		PolicyType = "POLICY_NEW_DEAL", Index = 5, Hash = 105,
		GovernmentSlotType = "SLOT_ECONOMIC",
	},
	POLICY_PUBLIC_WORKS = {
		PolicyType = "POLICY_PUBLIC_WORKS", Index = 6, Hash = 106,
		GovernmentSlotType = "SLOT_ECONOMIC",
	},
	POLICY_LIBERALISM = {
		PolicyType = "POLICY_LIBERALISM", Index = 7, Hash = 107,
		GovernmentSlotType = "SLOT_ECONOMIC",
	},
	POLICY_CRYPTOGRAPHY = {
		PolicyType = "POLICY_CRYPTOGRAPHY", Index = 8, Hash = 108,
		GovernmentSlotType = "SLOT_DIPLOMATIC",
	},
	POLICY_RATIONALISM = {
		PolicyType = "POLICY_RATIONALISM", Index = 9, Hash = 109,
		GovernmentSlotType = "SLOT_ECONOMIC",
	},
}
for _, name in ipairs({
	"POLICY_INTEGRATED_SPACE_CELL", "POLICY_LEVEE_EN_MASSE",
	"POLICY_LIGHTNING_WARFARE", "POLICY_FIVE_YEAR_PLAN", "POLICY_NEW_DEAL",
	"POLICY_PUBLIC_WORKS", "POLICY_LIBERALISM", "POLICY_CRYPTOGRAPHY",
	"POLICY_RATIONALISM", "POLICY_CONSCRIPTION",
}) do
	local row = policyRows[name]
	policyRows[row.Index] = row
end
setmetatable(policyRows, {
	__call = function()
		local rows, i = {}, 0
		for _, row in pairs(policyRows) do
			if type(row) == "table" then rows[#rows + 1] = row end
		end
		table.sort(rows, function(a, b) return a.Index < b.Index end)
		return function()
			i = i + 1
			return rows[i]
		end
	end,
})

local slotRows = {
	[1] = { GovernmentSlotType = "SLOT_MILITARY" },
	[2] = { GovernmentSlotType = "SLOT_MILITARY" },
	[3] = { GovernmentSlotType = "SLOT_MILITARY" },
	[4] = { GovernmentSlotType = "SLOT_ECONOMIC" },
	[5] = { GovernmentSlotType = "SLOT_ECONOMIC" },
	[6] = { GovernmentSlotType = "SLOT_ECONOMIC" },
	[7] = { GovernmentSlotType = "SLOT_DIPLOMATIC" },
	[8] = { GovernmentSlotType = "SLOT_WILDCARD" },
	[9] = { GovernmentSlotType = "SLOT_WILDCARD" },
}
GameInfo = setmetatable({ Policies = policyRows, GovernmentSlots = slotRows,
	Governments = {
		GOVERNMENT_COMMUNISM = { Index = 1, Hash = 201 },
		GOVERNMENT_DEMOCRACY = { Index = 2, Hash = 202 },
	},
}, {
	__index = function(_, key)
		if key == "UnitOperations" or key == "UnitCommands" then
			return setmetatable({}, { __index = function(_, name) return { Hash = name } end })
		end
		return stub()
	end,
})
setmetatable(_G, { __index = function(_, key)
	if EXPORTS[key] then return rawget(_G, key) end
	return stub()
end })

local host = {
	-- Old deck: Liberalism occupies the slot where the requested New Deal should
	-- land. The simulated host will reproduce the observed partial apply.
	slots = { 1, 2, 3, 4, 7, 6, 8, 9 },
	calls = {},
	unlockCost = 0,
	changeMade = false,
}

local function copy(list)
	local out = {}
	for i, value in pairs(list) do out[i] = value end
	return out
end

local culture = {}
function culture:GetCostToUnlockPolicies() return host.unlockCost end
function culture:CivicCompletedThisTurn() return host.civic end
function culture:PolicyChangeMade() return host.changeMade end
host.government = 1
function culture:GetCurrentGovernment() return host.government end
function culture:CanChangeGovernmentAtAll() return true end
function culture:IsGovernmentUnlocked() return true end
function culture:SetGovernmentChangeConsidered() end
function culture:RequestChangeGovernment(hash)
	if host.governmentReject then return false end
	if host.governmentThrow then error("government request failed") end
	if host.governmentSync then host.government = hash - 200 end
	return true
end
function culture:GetNumPolicySlots() return host.capacity or 8 end
function culture:GetSlotType(i) return host.slotTypes and host.slotTypes[i + 1] or i + 1 end
function culture:GetSlotPolicy(i) return host.slots[i + 1] or -1 end
function culture:IsPolicyUnlocked() return true end
function culture:IsPolicyBanned(hash) return host.banned == hash end
function culture:CanPolicyBeSlotted(hash) return host.unavailable ~= hash end
function culture:IsPolicyObsolete(hash) return host.obsolete == hash end
function culture:RequestPolicyChanges(clearList, addList)
	host.calls[#host.calls + 1] = { clear = copy(clearList), add = copy(addList) }
	if host.rejectPolicy then return false end
	if host.throwPolicy then error("native request failed") end
	for _, slot in ipairs(clearList) do host.slots[slot + 1] = -1 end
	for slot, hash in pairs(addList) do
		-- This is the host behavior under test: the call succeeds, but the newly
		-- unlocked New Deal is not applied and the old card remains in slot 4.
		if host.honour or hash ~= policyRows.POLICY_NEW_DEAL.Hash then
			for _, row in pairs(policyRows) do
				if type(row) == "table" and row.Hash == hash then
					host.slots[slot + 1] = row.Index
				end
			end
		elseif #clearList == 1 then
			-- A targeted retry is the repaired transaction; this time apply it.
			host.slots[slot + 1] = policyRows.POLICY_NEW_DEAL.Index
		else
			host.slots[slot + 1] = policyRows.POLICY_LIBERALISM.Index
		end
	end
end

local player = { GetCulture = function() return culture end }
local staged = arg[1] == "--staged" and assert(arg[2])
local agent = staged and staged .. "/CivvisSoloBody.lua" or here .. "/CivvisControlAgent.lua"
local chunk, err = loadfile(agent)
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, agent .. " raised at chunk load: " .. tostring(runtimeErr))

local applyOrder = rawget(_G, "CivvisApplyOrder")
assert(type(applyOrder) == "function", "CivvisApplyOrder was not exported")

local desired = table.concat({
	"POLICY_INTEGRATED_SPACE_CELL", "POLICY_LEVEE_EN_MASSE",
	"POLICY_LIGHTNING_WARFARE", "POLICY_FIVE_YEAR_PLAN", "POLICY_NEW_DEAL",
	"POLICY_PUBLIC_WORKS", "POLICY_CRYPTOGRAPHY", "POLICY_RATIONALISM",
}, ",")
local order = { kind = "policy_deck", verb = desired }

host.unavailable = policyRows.POLICY_NEW_DEAL.Hash
local rejected, refusal = applyOrder(player, 0, order, 99)
assert(not rejected and refusal == "unavailable_POLICY_NEW_DEAL",
	"an unlocked but government-exclusive card must be rejected")
assert(#host.calls == 0 and host.slots[5] == policyRows.POLICY_LIBERALISM.Index,
	"refusing an unavailable card must preserve the entire existing deck")
host.unavailable = nil
host.banned = policyRows.POLICY_NEW_DEAL.Hash
rejected, refusal = applyOrder(player, 0, order, 99)
assert(not rejected and refusal == "unavailable_POLICY_NEW_DEAL" and #host.calls == 0,
	"a Congress-banned card must not start a policy transaction")
host.banned = nil

local ok, reason = applyOrder(player, 0, order, 100)
assert(ok and reason == "policy_deck", "initial deck request failed: " .. tostring(reason))
assert(#host.calls == 1, "initial request count: " .. tostring(#host.calls))
assert(host.calls[1].clear[1] == 0 and host.calls[1].clear[8] == 7,
	"full request did not clear every zero-based slot")
assert(host.slots[5] == policyRows.POLICY_LIBERALISM.Index,
	"fixture did not reproduce the partial host apply")

ok, reason = applyOrder(player, 0, order, 100)
assert(not ok and reason == "policy_deck_same_turn",
	"same-turn duplicate was not deferred: " .. tostring(reason))
assert(#host.calls == 1, "same-turn replan raced a second host transaction")

ok, reason = applyOrder(player, 0, order, 101)
assert(ok and reason == "policy_deck_repair",
	"targeted repair failed: " .. tostring(reason))
assert(#host.calls == 2, "repair request count: " .. tostring(#host.calls))
assert(#host.calls[2].clear == 1 and host.calls[2].clear[1] == 4,
	"repair did not target the unwanted zero-based slot 4")
assert(host.calls[2].add[4] == policyRows.POLICY_NEW_DEAL.Hash,
	"repair did not add New Deal to slot 4")
assert(host.slots[5] == policyRows.POLICY_NEW_DEAL.Index,
	"New Deal was not present after targeted repair")

local function lastEvent(kind)
	for i = #LOG, 1, -1 do
		if LOG[i]:find('"kind":"' .. kind .. '"', 1, true) then return LOG[i] end
	end
	return nil
end
assert(lastEvent("policy_deck_deferred") ~= nil, "missing same-turn deferral telemetry")
local request = lastEvent("policy_deck_request")
assert(request ~= nil and request:find('"mode":"repair"', 1, true),
	"missing repair request telemetry")
assert(request:find('"repaired":"POLICY_NEW_DEAL"', 1, true),
	"repair telemetry did not name the missing card")
assert(request:find('"slot":4', 1, true) ~= nil
	and request:find('"current":"POLICY_LIBERALISM"', 1, true) ~= nil,
	"repair telemetry did not include the per-slot readback context")

-- A successful request is not a readback: the core still reports Communism.
local government = { kind = "government", verb = "GOVERNMENT_DEMOCRACY" }
local changed = { kind = "policy_deck", verb = desired:gsub("POLICY_NEW_DEAL", "POLICY_LIBERALISM") }
ok, reason = applyOrder(player, 0, government, 102)
assert(ok and host.government == 1, "fixture must leave the government request asynchronous")
local before = #host.calls
ok, reason = applyOrder(player, 0, changed, 102)
assert(not ok and reason == "policy_government_pending", "deck must wait for government readback")
assert(#host.calls == before and host.slots[5] == policyRows.POLICY_NEW_DEAL.Index,
	"pending government must preserve the old deck without a clear transaction")
ok, reason = applyOrder(player, 0, { kind = "policy", verb = "POLICY_LIBERALISM" }, 102)
assert(not ok and reason == "policy_government_pending", "single-card path must also wait")
local deferred = lastEvent("policy_deck_deferred")
assert(deferred:find('"why":"government_change_pending"', 1, true), "record an attributable deferral")

-- End Turn waits for the government, sends that deck once, and lets it land.
assert(CivvisPolicy.settleDeck(102, 10) and CivvisPolicy.settleDeck(102, 10.9))
assert(#host.calls == before, "nothing is sent before the government reads back")
-- Simulate the core applying the government and moving typed slot indices.
host.government = 2
host.slotTypes = { 4, 2, 3, 1, 5, 6, 7, 8 }
host.slots[1], host.slots[4] = host.slots[4], host.slots[1]
assert(CivvisPolicy.settleDeck(102, 10.95) and #host.calls == before + 1, "readback must release the same-turn deck")
assert(CivvisPolicy.settleDeck(102, 11.1) and #host.calls == before + 1, "sent once, and given time")
assert(not CivvisPolicy.settleDeck(102, 11.3) and CivvisPolicy.waiting == nil, "then the turn ends")
assert(not CivvisPolicy.settleDeck(102, 11.4) and #host.calls == before + 1)
for slot, hash in pairs(host.calls[#host.calls].add) do
	local slotType = slotRows[host.slotTypes[slot + 1]].GovernmentSlotType
	for _, card in pairs(policyRows) do
		if type(card) == "table" and card.Hash == hash then
			assert(slotType == "SLOT_WILDCARD" or slotType == card.GovernmentSlotType,
				"transaction must use the new native slot indices")
		end
	end
end

-- A request that never lands expires on the next fresh turn, not forever.
ok = applyOrder(player, 0, { kind = "government", verb = "GOVERNMENT_COMMUNISM" }, 104)
assert(ok)
ok, reason = applyOrder(player, 0, order, 104)
assert(not ok and reason == "policy_government_pending")
-- (nor does the turn wait for it more than a second, or a later turn at all)
local waiting = CivvisPolicy.waiting
assert(CivvisPolicy.settleDeck(104, 20) and not CivvisPolicy.settleDeck(104, 21.1) and CivvisPolicy.waiting == nil)
CivvisPolicy.waiting = waiting; waiting.since = nil
assert(not CivvisPolicy.settleDeck(105, 22) and CivvisPolicy.waiting == nil)
ok, reason = applyOrder(player, 0, order, 105)
assert(reason ~= "policy_government_pending", "unconfirmed old request must not poison a fresh turn")

host.governmentReject = true
ok, reason = applyOrder(player, 0, { kind = "government", verb = "GOVERNMENT_COMMUNISM" }, 106)
assert(not ok and reason == "government_rejected", "explicit native rejection is not success")
ok, reason = applyOrder(player, 0, changed, 106)
assert(reason ~= "policy_government_pending", "rejected request must not create a pending transition")
host.governmentReject = false
host.governmentThrow = true
ok, reason = applyOrder(player, 0, { kind = "government", verb = "GOVERNMENT_COMMUNISM" }, 107)
assert(not ok and reason == "throw")
host.governmentThrow = false
host.governmentSync = true
ok = applyOrder(player, 0, { kind = "government", verb = "GOVERNMENT_COMMUNISM" }, 108)
assert(ok and host.government == 1)
ok, reason = applyOrder(player, 0, changed, 108)
assert(reason ~= "policy_government_pending", "synchronous native readback needs no artificial delay")

-- A positive native UI quote is a lock even when the direct API would accept
-- it; no clear/add transaction or automatic fallback may bypass that window.
host.slots = { 1, 2, 3, 4, 7, 6, 8, 9 }
host.slotTypes = nil
host.unlockCost = 115
local held = copy(host.slots)
before = #host.calls
ok, reason = applyOrder(player, 0, order, 200)
assert(not ok and reason == "policy_change_locked" and #host.calls == before)
for i, card in pairs(held) do assert(host.slots[i] == card) end
host.unlockCost = 0
host.changeMade = true
ok, reason = applyOrder(player, 0, order, 200)
assert(not ok and reason == "policy_change_pending" and #host.calls == before)
host.changeMade = false
host.unlockCost = nil
ok, reason = applyOrder(player, 0, order, 200)
assert(not ok and reason == "policy_change_unknown" and #host.calls == before)
host.unlockCost = 0
ok, reason = applyOrder(player, 0, order, 200)
assert(ok and #host.calls == before + 1,
	"a deferred request must not poison a later confirmed free window")

-- Preserve acknowledgement of an already-observed complete deck while locked.
host.slots = { 1, 2, 3, 4, 5, 6, 8, 9 }
host.unlockCost = 115
before = #host.calls
ok, reason = applyOrder(player, 0, order, 201)
assert(ok and reason == "policy_deck_already_applied" and #host.calls == before)

-- The single-card path must obey the same window before writing an empty slot.
host.slots = { 1, 2, 3, -1, 5, 6, 8, 9 }
local single = { kind = "policy", verb = "POLICY_LIBERALISM" }
ok, reason = applyOrder(player, 0, single, 202)
assert(not ok and reason == "policy_change_locked" and #host.calls == before)
host.unlockCost = 0
host.changeMade = true
ok, reason = applyOrder(player, 0, single, 202)
assert(not ok and reason == "policy_change_pending" and #host.calls == before)
host.changeMade = false
host.unlockCost = nil
ok, reason = applyOrder(player, 0, single, 202)
assert(not ok and reason == "policy_change_unknown" and #host.calls == before)
host.unlockCost = 0
ok, reason = applyOrder(player, 0, single, 202)
assert(ok and #host.calls == before + 1 and host.slots[4] == 7)

-- A civic replaces Conscription in place. The engine now displays the
-- requested deck even when the new upkeep modifier has not taken effect.
local old = { kind = "policy_deck", verb = changed.verb:gsub("POLICY_LEVEE_EN_MASSE", "POLICY_CONSCRIPTION") }
host.slots = { 1, 2, 3, 4, 7, 6, 8, 9 }
assert(applyOrder(player, 0, old, 300))
assert(host.slots[2] == 10)
host.slots[2], host.obsolete = 2, policyRows.POLICY_CONSCRIPTION.Hash
before = #host.calls
host.unlockCost = 80
ok, reason = applyOrder(player, 0, changed, 301)
assert(not ok and reason == "policy_change_locked" and #host.calls == before,
	"a matching hand after an obsolete card needs a free confirmation")
host.unlockCost = 0
host.rejectPolicy = true
ok, reason = applyOrder(player, 0, changed, 301)
assert(not ok and reason == "policy_deck_rejected" and #host.calls == before + 1)
assert(lastEvent("policy_deck_request"):find('"pcall_result":false', 1, true))
host.rejectPolicy = false
ok, reason = applyOrder(player, 0, changed, 301)
assert(not ok and reason == "policy_deck_same_turn" and #host.calls == before + 1)
host.throwPolicy = true
ok, reason = applyOrder(player, 0, changed, 302)
assert(not ok and reason == "throw")
host.throwPolicy = false
ok, reason = applyOrder(player, 0, changed, 303)
assert(ok and reason == "policy_deck" and #host.calls == before + 3)
assert(#host.calls[#host.calls].clear == 8 and host.calls[#host.calls].add[1] == 102)
ok, reason = applyOrder(player, 0, changed, 304)
assert(ok and reason == "policy_deck_already_applied" and #host.calls == before + 3)

-- When the planner keeps the whole observed deck, it sends no order.
-- Exercise the same End Turn boundary as an asynchronous government change.
host.obsolete = nil
assert(applyOrder(player, 0, old, 305))
host.slots[2], host.obsolete = 2, policyRows.POLICY_CONSCRIPTION.Hash
host.pid, host.turn, host.active, host.strategic, host.multi, host.civic = 0, 306, true, true, false, true
Game = {
	GetCurrentGameTurn = function() return host.turn end,
	GetLocalPlayer = function() return host.pid end,
	IsAllowStrategicCommands = function(id) return id == 0 and host.strategic end,
}
GameConfiguration = { IsAnyMultiplayer = function() return host.multi end }
Players = { [0] = player, [1] = player }
function player:IsTurnActive() return host.active end
before = #host.calls
local function blocked(key, value)
	local saved = host[key]
	host[key] = value
	assert(not CivvisPolicy.settleDeck(306, 40) and #host.calls == before, "unexpected confirmation for " .. key)
	host[key] = saved
end
blocked("pid", 1)
blocked("turn", 305)
blocked("active", false)
blocked("strategic", false)
blocked("multi", true)
blocked("civic", false)
blocked("civic", nil)
blocked("unlockCost", 115)
blocked("unlockCost", nil)
blocked("changeMade", true)
blocked("obsolete", nil)
blocked("slots", { 1, 2, 3, 4, -1, 6, 8, 9 })
blocked("slots", { 1, 2, 3, 4, 6, 6, 8, 9 })
blocked("banned", 102)
blocked("unavailable", 102)
assert(CivvisPolicy.settleDeck(306, 41) and #host.calls == before + 1)
assert(CivvisPolicy.settleDeck(306, 41.1) and not CivvisPolicy.settleDeck(306, 41.4))
host.turn = 307
assert(not CivvisPolicy.settleDeck(307, 42) and #host.calls == before + 1)
host.turn, host.government = 308, 2
assert(CivvisPolicy.settleDeck(308, 43) and #host.calls == before + 2)
assert(not CivvisPolicy.settleDeck(308, 43.4))
for slot, hash in pairs(host.calls[#host.calls].add) do
	assert(hash == policyRows[host.slots[slot + 1]].Hash)
end

-- A reload starts without a prior submission. Ordinary hand changes
-- advance the baseline, but a locked transition must survive readback.
local function observe(t)
	local names = {}
	for _, index in ipairs(host.slots) do names[#names + 1] = policyRows[index].PolicyType end
	CivvisPolicy.observe(0, culture, names, t, culture:GetNumPolicySlots())
end
CivvisPolicy.full_deck = nil
before = #host.calls
host.obsolete, host.slots[2] = nil, 10
observe(309)
host.slots[2] = 2
observe(310)
host.turn, host.obsolete = 311, 110
assert(not CivvisPolicy.settleDeck(311, 44) and #host.calls == before)
host.obsolete, host.slots[2] = nil, 10
observe(312)
host.turn, host.obsolete, host.slots[2], host.unlockCost = 313, 110, 2, 50
observe(313)
assert(not CivvisPolicy.settleDeck(313, 45) and #host.calls == before)
host.turn, host.unlockCost = 314, 0
observe(314)
assert(CivvisPolicy.settleDeck(314, 46) and #host.calls == before + 1)
assert(not CivvisPolicy.settleDeck(314, 46.4))
host.turn = 315
observe(315)
assert(not CivvisPolicy.settleDeck(315, 47) and #host.calls == before + 1)

-- The same government can gain or lose a slot. The host may already
-- have filled it before the planner sees the hand. The retained cards
-- can lose their effects here too (civvis-t12-20261215T034837Z t199).
before = #host.calls
host.turn, host.capacity, host.honour = 316, 9, true
assert(not CivvisPolicy.settleDeck(316, 48) and #host.calls == before, "never clear an incomplete deck")
host.slots[9] = 5
observe(316)
assert(CivvisPolicy.settleDeck(316, 49) and #host.calls == before + 1, "confirm after a new slot")
assert(#host.calls[#host.calls].clear == 9 and host.calls[#host.calls].add[8] == 105)
assert(not CivvisPolicy.settleDeck(316, 49.4))
host.turn, host.capacity, host.slots[9] = 317, 8, nil
observe(317)
ok, reason = applyOrder(player, 0, changed, 317)
assert(ok and reason == "policy_deck" and #host.calls == before + 2)
assert(#host.calls[#host.calls].clear == 8 and host.calls[#host.calls].add[8] == nil)
assert(not CivvisPolicy.settleDeck(317, 50))

-- A save can already have lost the effects. The icons survive loading
-- and the government never changes again. A missing per-unit discount
-- is independent evidence even if the current army costs nothing.
local treasury = {}
function player:GetTreasury() return treasury end
function treasury:GetMaintDiscountPerUnit()
	if host.brokenTreasury then error("no treasury") end
	return host.discount
end
local function loaded(t, index, discount)
	CivvisPolicy.full_deck = nil
	host.turn, host.slots[2], host.discount = t, index, discount
	observe(t)
end
before = #host.calls
host.obsolete, host.unlockCost, host.changeMade = nil, 0, false
loaded(318, 10, 0)
assert(CivvisPolicy.settleDeck(318, 51) and #host.calls == before + 1,
	"loaded Conscription had no discount and no prior government to compare")
local sent = host.calls[#host.calls]
assert(#sent.clear == 8 and sent.add[1] == 110)
for i, index in ipairs(host.slots) do assert(sent.add[i - 1] == policyRows[index].Hash) end
assert(not CivvisPolicy.settleDeck(318, 51.4))
host.turn = 319
observe(319)
assert(not CivvisPolicy.settleDeck(319, 52) and #host.calls == before + 1, "no repeated submission")

-- Confirm once at the first free opportunity. Recheck the discount
-- then, as the game can also restore the effects on its own.
before = #host.calls
host.unlockCost = 275
loaded(320, 2, 0)
assert(not CivvisPolicy.settleDeck(320, 53))
host.turn, host.unlockCost = 321, 0
observe(321)
assert(CivvisPolicy.settleDeck(321, 54) and #host.calls == before + 1)
assert(host.calls[#host.calls].add[1] == 102 and not CivvisPolicy.settleDeck(321, 54.4))
before = #host.calls
loaded(322, 2, 0)
host.discount = 2
assert(not CivvisPolicy.settleDeck(322, 55))
loaded(323, 10, 1)
assert(not CivvisPolicy.settleDeck(323, 56))
loaded(324, 10, nil)
assert(not CivvisPolicy.settleDeck(324, 57))
host.brokenTreasury = true
loaded(325, 10, 0)
assert(not CivvisPolicy.settleDeck(325, 58))
host.brokenTreasury, host.multi = false, true
loaded(326, 10, 0)
assert(not CivvisPolicy.settleDeck(326, 59))
host.multi = false
loaded(327, 10, 0)
policyRows[11] = { PolicyType = "POLICY_AGOGE", Index = 11, Hash = 111, GovernmentSlotType = "SLOT_MILITARY" }
policyRows.POLICY_AGOGE = policyRows[11]
host.slots[2] = 11
assert(not CivvisPolicy.settleDeck(327, 60) and #host.calls == before)

-- On a loaded turn 5 the game reported all four policies active even
-- though only Discipline still had a modifier. No upkeep card was held.
-- An instance belonging to someone else must not mask a lost effect.
local scans, foreign = 0, 0
local links = {
	{ PolicyType = "POLICY_AGOGE", ModifierId = "missing" },
	{ PolicyType = "POLICY_FIVE_YEAR_PLAN", ModifierId = "present" },
}
GameInfo.PolicyModifiers = function()
	local i = 0
	return function() i = i + 1; return links[i] end
end
GameInfo.Modifiers = {
	missing = { RunOnce = false, Permanent = false, NewOnly = false },
	present = { RunOnce = 0, Permanent = 0, NewOnly = 0 },
}
GameEffects = {
	GetModifierCount = function() return host.count or 3 end,
	GetModifiers = function() scans = scans + 1; return { 40, 41, 42 } end,
	GetModifierOwner = function(id) return id end,
	GetObjectType = function(id)
		if id == 41 and host.unknown == "type" then return end
		return id == 42 and "LOC_MODIFIER_OBJECT_CITY" or "LOC_MODIFIER_OBJECT_PLAYER"
	end,
	GetObjectsPlayerId = function(id)
		if id == 41 and host.unknown == "player" then return end
		return id == 41 and not host.recovered and 1 or 0
	end,
	GetModifierDefinition = function(id)
		if id == 42 or (id == 41 and not host.recovered) then foreign = foreign + 1 end
		if host.throws then error("unavailable") end
		if id == 41 and host.unknown == "definition" then return {} end
		return { Id = id == 40 and "present" or "missing" }
	end,
}
function culture:IsPolicyActive() return true end
local function resume(t)
	CivvisPolicy.full_deck, CivvisPolicy.savedHand = nil, nil
	host.turn, host.discount, host.changeMade = t, 0, false
	observe(t)
end
-- A seat of the Steam mod, in a game without golden cards (policy_golden_cards_test.lua).
CivvisSolo = { channel = stub() }
CivvisControlConfig.SoloEmbedded = true
host.unlockCost = 90
resume(328)
assert(not CivvisPolicy.settleDeck(328, 61) and scans == 0)
host.turn, host.unlockCost = 329, 0
observe(329)
assert(CivvisPolicy.settleDeck(329, 62) and #host.calls == before + 1,
	"a loaded full hand with no maintenance card lost a player-owned effect")
for i, id in ipairs(host.slots) do assert(host.calls[#host.calls].add[i - 1] == policyRows[id].Hash) end
assert(scans == 1 and foreign == 0)
before = #host.calls
assert(not CivvisPolicy.settleDeck(329, 63))
host.turn = 330
observe(330)
assert(not CivvisPolicy.settleDeck(330, 64) and scans == 1)

-- A bound but conditional modifier is not missing. A new game, a
-- partial first hand or a failed read must not cause a confirmation.
host.recovered = true
resume(331)
assert(not CivvisPolicy.settleDeck(331, 65) and scans == 2)
host.recovered, host.turn = false, 332
observe(332)
assert(not CivvisPolicy.settleDeck(332, 66) and scans == 2)
resume(1)
assert(not CivvisPolicy.settleDeck(1, 67) and scans == 2)
host.capacity = 9
resume(333)
host.capacity, host.turn = 8, 334
observe(334)
assert(not CivvisPolicy.settleDeck(334, 68) and scans == 2)
for _, field in ipairs({"Permanent", "RunOnce", "NewOnly", "OwnerRequirementSetId"}) do
	GameInfo.Modifiers.missing[field] = true
	resume(host.turn + 1)
	assert(not CivvisPolicy.settleDeck(host.turn, 69), field)
	GameInfo.Modifiers.missing[field] = field ~= "OwnerRequirementSetId" and 0 or nil
end
host.count = 4
resume(339)
assert(not CivvisPolicy.settleDeck(339, 70))
host.count, host.throws = nil, true
resume(340)
assert(not CivvisPolicy.settleDeck(340, 71) and #host.calls == before and foreign == 0)
host.throws, host.recovered = false, true
for _, field in ipairs({"type", "player", "definition"}) do
	host.unknown = field
	resume(host.turn + 1)
	assert(not CivvisPolicy.settleDeck(host.turn, 72), field)
end
host.unknown, host.recovered = nil, false
links[3] = {PolicyType = "POLICY_ANOTHER", ModifierId = "missing"}
resume(344)
assert(not CivvisPolicy.settleDeck(344, 73))
links[3] = nil
resume(345)
local checks = scans
host.slots[1], host.slots[2] = host.slots[2], host.slots[1]
assert(not CivvisPolicy.settleDeck(345, 74) and scans == checks)
assert(#host.calls == before and foreign == 0)

realPrint(staged and "policy_deck_repair_test: packaged policies ok"
	or "ok   policy repairs, native locks and government and civic transitions preserve slot ordering")
