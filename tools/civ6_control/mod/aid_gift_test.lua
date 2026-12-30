-- Offline regression for the Aid Request direct-Gold finisher.
--
-- Firaxis scores ordinary Gold gifts to an Aid Request's target.  The bridge
-- must send exactly the bounded amount CIVVIS chose, through a normal PROPOSED
-- working deal, without opening a UI session, accepting a counteroffer, or
-- silently sending a partial gift that cannot take first place.
--
-- Run: lua5.1 tools/civ6_control/mod/aid_gift_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
setmetatable(_G, { __index = function(_, key)
	if key == "CivvisApplyOrder" then return rawget(_G, key); end
	return stub()
end })

CivvisControlConfig = {}

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))

local applyOrder = rawget(_G, "CivvisApplyOrder")
assert(type(applyOrder) == "function",
	"CivvisControlAgent.lua did not export CivvisApplyOrder")
local realTrade = rawget(_G, "CivvisTrade")

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", name, tostring(got)))
	end
end

local function fixture(opts)
	opts = opts or {}
	local state = { calls = {} }
	local function call(name)
		state.calls[#state.calls + 1] = name
	end

	local gift = {}
	function gift:SetDuration(value)
		state.duration = value
		call("duration")
	end
	function gift:GetMaxAmount()
		return opts.goldMax or 9999
	end
	function gift:SetAmount(value)
		state.amount = value
		state.onTable = opts.clamped or value
		call("amount")
	end
	function gift:GetAmount() return state.onTable end
	function gift:GetFromPlayerID() return state.itemOwner end
	function gift:GetDuration() return state.duration end
	function gift:GetType() return state.itemKind end
	function gift:IsValid()
		return opts.goldValid ~= false
	end
	function gift:GetID()
		return 91
	end

	local deal = {}
	function deal:Items()
		local remaining = opts.removed and 0 or opts.duplicate and 2 or 1
		return function()
			if remaining > 0 then remaining = remaining - 1; return gift end
		end
	end
	function deal:AddItemOfType(kind, owner)
		state.itemKind, state.itemOwner = kind, owner
		call("item")
		if opts.noGoldItem then return nil end
		return gift
	end
	function deal:Validate()
		state.validationCount = (state.validationCount or 0) + 1
		call("validate")
		if opts.newPending then state.newPending = opts.newPending end
		if opts.throwValidate then error("validation interrupted") end
		if opts.perTurn then state.duration = 30 end
		if opts.reverse then state.itemOwner = 0 end
		if opts.adjusted then state.onTable = opts.adjusted end
	end
	function deal:IsValid()
		call("valid")
		return opts.dealValid ~= false
	end
	function deal:RemoveItemByID(id)
		state.removed = id
		call("remove")
	end

	DealDirection = { OUTGOING = "outgoing" }
	DealItemTypes = { GOLD = "gold" }
	DealProposalAction = { PROPOSED = "proposed", EQUALIZE = "equalize" }
	Players = setmetatable({}, {
		__index = function()
			return { IsMajor = function() return opts.major ~= false end }
		end,
	})
	CivvisTrade = { pending = opts.tradePending and { [11] = { turn = opts.tradePending } } or {}, asked = {},
		awaitsAnswer = realTrade.awaitsAnswer, abandon = function() end }
	DealManager = {
		HasPendingDeal = function(pid, subject)
			state.pendingArgs = { pid, subject }
			call("pending")
			if state.newPending == pid then return true end
			return opts.pending or false
		end,
		ClearWorkingDeal = function(direction, pid, subject)
			state.clearArgs = { direction, pid, subject }
			state.clears, state.onTable = (state.clears or 0) + 1, 0
			call("clear")
		end,
		GetWorkingDeal = function(direction, pid, subject)
			state.dealArgs = { direction, pid, subject }
			call("working")
			if opts.noWorkingDeal then return nil end
			return deal
		end,
		SendWorkingDeal = function(action, pid, subject)
			state.sendArgs = { action, pid, subject }
			call("send")
			if opts.throwSend then error("after sending") end
		end,
	}
	DiplomacyManager = {
		RequestSession = function()
			state.openedSession = true
		end,
	}

	local player = {
		GetDiplomacy = function()
			return {
				HasMet = function(_, subject)
					state.metSubject = subject
					return opts.met ~= false
				end,
				IsAtWarWith = function(_, subject)
					state.warSubject = subject
					return opts.atWar or false
				end,
			}
		end,
		GetTreasury = function()
			return { GetGoldBalance = function() return opts.gold or 500 end }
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

local function aidOrder(pid, subject, player, turn, amount, emergency)
	return applyOrder(player, pid, {
		kind = "aid_gift",
		subject = tostring(subject),
		verb = emergency or "EMERGENCY_SEND_AID",
		x = tostring(amount),
	}, turn)
end

-- A valid request is one exact, sender-owned, zero-duration Gold item and a
-- direct normal offer. It never opens a deal UI, so the unattended closer
-- cannot automatically refuse it before the recipient sees it.
local happy, happyPlayer = fixture()
local submitted, reason = aidOrder(7, 11, happyPlayer, 10, 151)
check("gift submits", submitted, true)
check("gift says submitted", reason, "aid_gift_submitted")
check("gift checks pending first", happy.pendingArgs[1] .. ":" .. happy.pendingArgs[2], "7:11")
check("gift clears outgoing work", happy.clearArgs[1], "outgoing")
check("gift keeps players", happy.clearArgs[2] .. ":" .. happy.clearArgs[3], "7:11")
check("gift item is Gold", happy.itemKind, "gold")
check("gift belongs to sender", happy.itemOwner, 7)
check("gift is lump sum", happy.duration, 0)
check("gift keeps exact score amount", happy.amount, 151)
check("gift validates before send", callAt(happy, "validate") < callAt(happy, "send"), true)
check("gift checks final validity", callAt(happy, "valid") ~= nil, true)
check("gift uses direct proposal", happy.sendArgs[1], "proposed")
check("gift proposal keeps players", happy.sendArgs[2] .. ":" .. happy.sendArgs[3], "7:11")
check("gift opens no UI session", happy.openedSession, nil)
check("the submitted amount stays on the table", happy.onTable, 151)

-- A rejected offer can leave its Gold on the table before the game
-- ever opens a negotiation. The next conversation would show a gift.
for n, trial in ipairs({
	{ name = "refused tribute", opts = { dealValid = false }, reason = "invalid_deal" },
	{ name = "interrupted tribute", opts = { throwValidate = true }, reason = "throw" },
	{ name = "smaller amount", opts = { clamped = 20 }, reason = "gold_invalid" },
	{ name = "zero amount", opts = { clamped = 0 }, reason = "gold_invalid" },
	{ name = "invalid aid", opts = { dealValid = false }, reason = "invalid_deal", aid = true },
	{ name = "removed item", opts = { removed = true }, reason = "gold_invalid" },
	{ name = "changed duration", opts = { perTurn = true }, reason = "gold_invalid" },
	{ name = "changed payer", opts = { reverse = true }, reason = "gold_invalid" },
	{ name = "duplicate Gold", opts = { duplicate = true }, reason = "gold_invalid" },
	{ name = "changed after validation", opts = { adjusted = 25 }, reason = "gold_invalid" },
}) do
	local s, p = fixture(trial.opts)
	local ok, why = aidOrder(7, 60 + n, p, 137, 40, trial.aid and "EMERGENCY_SEND_AID" or "TRIBUTE")
	check(trial.name .. " is refused", ok, false)
	check(trial.name .. " keeps the reason", why, trial.reason)
	check(trial.name .. " is never sent", s.sendArgs, nil)
	check(trial.name .. " leaves no Gold", s.onTable, 0)
	check(trial.name .. " clears only the outgoing pair",
		table.concat(s.clearArgs, ":"), "outgoing:7:" .. (60 + n))
end
for n, opts in ipairs({
	{ throwSend = true }, { dealValid = false, newPending = 7 }, { dealValid = false, newPending = 73 },
}) do
	local s, p = fixture(opts)
	aidOrder(7, 70 + n, p, 137, 40, "TRIBUTE")
	check("do not clear after dispatch or a pending offer " .. n, s.clears, 1)
end

-- Exact means exact: if the host's item cap or treasury cannot make the lead,
-- remove the half-built item and leave score at zero rather than sending a
-- smaller, strategically useless gift.
local capped, cappedPlayer = fixture({ goldMax = 150 })
submitted, reason = aidOrder(7, 12, cappedPlayer, 10, 151)
check("capped gift does not submit", submitted, false)
check("capped gift is named", reason, "gold_limit")
check("capped gift is removed", capped.removed, 91)
check("capped gift does not set partial amount", capped.amount, nil)
check("capped gift does not send", capped.sendArgs, nil)

local poor, poorPlayer = fixture({ gold = 150 })
submitted, reason = aidOrder(7, 13, poorPlayer, 10, 151)
check("poor gift does not submit", submitted, false)
check("poor gift is named", reason, "unaffordable")
check("poor gift does not clear a deal", poor.clearArgs, nil)
check("poor gift does not send", poor.sendArgs, nil)

-- Existing host offers, open EQUALIZE work, or an unsafe recipient keep the
-- host state untouched. These checks complement Rust's mirror-side target
-- filter, because state may change between export and actuation.
local pending, pendingPlayer = fixture({ pending = true })
submitted, reason = aidOrder(7, 14, pendingPlayer, 10, 151)
check("host pending gift is not rebuilt", submitted, false)
check("host pending reason", reason, "pending")
check("host pending does not clear", pending.clearArgs, nil)

local trading, tradingPlayer = fixture({ tradePending = 19 })
submitted, reason = aidOrder(7, 11, tradingPlayer, 20, 151)
check("equalize work blocks gift", submitted, false)
check("equalize work reason", reason, "aid_gift_trade_pending")
check("equalize work does not clear", trading.clearArgs, nil)
-- An offer the rival left unanswered for `TradeResponseTurns` holds nothing back.
local _, oldPlayer = fixture({ tradePending = 9 })
submitted, reason = aidOrder(7, 11, oldPlayer, 20, 151)
check("an old offer does not block the gift", submitted, true)

for _, unsafe in ipairs({
	{ name = "unmet", opts = { met = false }, reason = "aid_gift_not_met" },
	{ name = "war", opts = { atWar = true }, reason = "aid_gift_at_war" },
	{ name = "minor", opts = { major = false }, reason = "aid_gift_not_major" },
}) do
	local guarded, guardedPlayer = fixture(unsafe.opts)
	submitted, reason = aidOrder(7, 20, guardedPlayer, 10, 151)
	check(unsafe.name .. " gift does not submit", submitted, false)
	check(unsafe.name .. " gift is named", reason, unsafe.reason)
	check(unsafe.name .. " gift does not clear", guarded.clearArgs, nil)
end

-- A successful normal offer is in the engine and may not be recreated on the
-- same turn's next frame. A different recipient keeps the regression
-- independent from the previous cases' local cooldown keys.
local first, firstPlayer = fixture()
aidOrder(7, 31, firstPlayer, 40, 151, "EMERGENCY_SEND_MILITARY_AID")
local retry, retryPlayer = fixture()
submitted, reason = aidOrder(7, 31, retryPlayer, 40, 151, "EMERGENCY_SEND_MILITARY_AID")
check("gift cooldown does not resubmit", submitted, false)
check("gift cooldown is named", reason, "aid_gift_cooldown")
check("gift cooldown does not clear", retry.clearArgs, nil)
-- The next turn's scoreboard counts that gift, so a second one answers a rival
-- that has passed us since: the request can close on that turn.
local answer, answerPlayer = fixture()
submitted, reason = aidOrder(7, 31, answerPlayer, 41, 200, "EMERGENCY_SEND_MILITARY_AID")
check("a gift on the next turn submits", submitted, true)
check("a gift on the next turn says submitted", reason, "aid_gift_submitted")
check("a gift on the next turn keeps its amount", answer.amount, 200)

-- `tribute-buys-the-friendship`: a TRIBUTE is the same exact one-way Gold
-- offer; any other verb is still refused before the host is touched.
local tribute, tributePlayer = fixture()
submitted, reason = aidOrder(7, 41, tributePlayer, 50, 130, "TRIBUTE")
check("tribute submits", submitted, true)
check("tribute says submitted", reason, "aid_gift_submitted")
check("tribute item is Gold", tribute.itemKind, "gold")
check("tribute keeps exact amount", tribute.amount, 130)
check("tribute uses direct proposal", tribute.sendArgs and tribute.sendArgs[1], "proposed")
check("tribute opens no UI session", tribute.openedSession, nil)
local tooSoon, tooSoonPlayer = fixture()
submitted, reason = aidOrder(7, 41, tooSoonPlayer, 79, 130, "TRIBUTE")
check("a second tribute inside the window does not submit", submitted, false)
check("a second tribute is named", reason, "aid_gift_cooldown")
check("a second tribute does not clear", tooSoon.clearArgs, nil)
local nextGift, nextGiftPlayer = fixture()
submitted, reason = aidOrder(7, 41, nextGiftPlayer, 80, 130, "TRIBUTE")
check("a tribute after the window submits", submitted, true)
local stray, strayPlayer = fixture()
submitted, reason = aidOrder(7, 42, strayPlayer, 50, 130, "BRIBE")
check("unknown gift verb does not submit", submitted, false)
check("unknown gift verb is named", reason, "aid_gift_unknown_emergency")
check("unknown gift verb does not clear", stray.clearArgs, nil)

-- Keep the tested arm wired to the real order handler and prevent a future
-- regression to a price negotiation or UI path that would cease to be a gift.
local src = assert(io.open(here .. "/CivvisControlAgent.lua")):read("*a")
local aidAt = assert(src:find('if kind == "aid_gift" then', 1, true))
local sellAt = assert(src:find('if kind == "sell" then', aidAt, true))
local aidArm = src:sub(aidAt, sellAt - 1)
check("aid arm calls exact submitter", aidArm:find(
	"pcall(submitAidGift, subject, amount, borders, perTurn)", 1, true) ~= nil, true)
check("aid arm opens no UI session",
	aidArm:find("DiplomacyManager.RequestSession", 1, true) == nil, true)
check("aid arm does not negotiate a price",
	aidArm:find("DealProposalAction.EQUALIZE", 1, true) == nil, true)
check("gift helper uses normal proposal",
	src:find("local function submitAidGift(subject, asked, borders, perTurn)", 1, true) ~= nil
		and src:find("DealManager.SendWorkingDeal(DealProposalAction.PROPOSED, pid, subject);", 1, true) ~= nil,
	true)
check("test reaches actual order handler",
	src:find("CivvisApplyOrder = applyOrder;", 1, true) ~= nil, true)

if failures > 0 then
	print(string.format("\n%d check(s) failed", failures))
	os.exit(1)
end
print("\nall direct Aid Request gift checks passed")
