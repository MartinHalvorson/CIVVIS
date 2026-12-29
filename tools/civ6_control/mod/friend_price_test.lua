-- The attitude lines and the gift price the board carries (`attitude_rules`),
-- and the frame a gift to a Neutral rival opens for the friendship ask.
--
-- Run: lua5.1 tools/civ6_control/mod/friend_price_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
setmetatable(_G, { __index = function(_, key)
	if string.sub(key, 1, 6) == "Civvis" then return rawget(_G, key); end
	return stub()
end })
CivvisControlConfig = { FriendshipAsksNeutral = true, ReplanFrames = 3 }
local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", name, tostring(got)))
	end
end
local function rows(list)
	return function()
		local index = 0
		return function() index = index + 1; return list[index] end
	end
end

-- RHAI v5's rows (RH_Diplomacy.xml, RH_Standard_Offset.sql), among others.
local reads = 0
local arguments = rows({
	{ ModifierId = "STANDARD_DIPLOMATIC_ONE_SIDED_TRADES", Name = "MaxValue", Value = "14" },
	{ ModifierId = "STANDARD_DIPLOMATIC_ONE_SIDED_TRADES", Name = "TradeValuePerModifierPoint", Value = "35" },
	{ ModifierId = "SOMETHING_ELSE", Name = "TradeValuePerModifierPoint", Value = "3" },
})
GameInfo = {
	DiplomaticStateTransitions = rows({
		{ BaseState = "DIPLO_STATE_FRIENDLY", TransitionState = "DIPLO_STATE_NEUTRAL", RequireTransitionMin = 0, AllowTransitionMax = 20 },
		{ BaseState = "DIPLO_STATE_NEUTRAL", TransitionState = "DIPLO_STATE_FRIENDLY", RequireTransitionMax = 15, AllowTransitionMin = -5 },
		{ BaseState = "DIPLO_STATE_NEUTRAL", TransitionState = "DIPLO_STATE_UNFRIENDLY", RequireTransitionMin = -10, AllowTransitionMax = 0 },
		{ BaseState = "DIPLO_STATE_UNFRIENDLY", TransitionState = "DIPLO_STATE_NEUTRAL", RequireTransitionMax = 10, AllowTransitionMin = -5 },
	}),
	ModifierArguments = function() reads = reads + 1; return arguments() end,
}
local tools = rawget(_G, "CivvisK")
local rules = tools.attitudeRules()
check("Unfriendly warms at", rules.unfriendly_warms_at, 10)
check("Neutral cools to", rules.neutral_cools_to, 0)
check("Neutral warms from", rules.neutral_warms_from, -5)
check("Gold a point", rules.gold_per_point, 35)
tools.attitudeRules()
check("the tables are read once", reads, 1)

-- A gift to a Neutral rival opens one more frame, and waits for its answer.
local frames, applyOrder = rawget(_G, "CivvisFrames"), rawget(_G, "CivvisApplyOrder")
local mood, waiting = 0, false
GameInfo.DiplomaticStates = { [0] = { StateType = "DIPLO_STATE_NEUTRAL" }, [2] = { StateType = "DIPLO_STATE_UNFRIENDLY" } }
Players = setmetatable({}, { __index = function()
	return {
		IsMajor = function() return true end,
		GetDiplomaticAI = function() return { GetDiplomaticStateIndex = function() return mood end } end,
	}
end })
DealDirection = { OUTGOING = 1 }
DealItemTypes = { GOLD = 1 }
DealProposalAction = { PROPOSED = 1 }
local item = { SetDuration = function(self, v) self.duration = v end, GetMaxAmount = function() return 999 end,
	SetAmount = function(self, v) self.amount = v end, IsValid = function() return true end,
	GetDuration = function(self) return self.duration end, GetAmount = function(self) return self.amount end,
	GetType = function() return DealItemTypes.GOLD end, GetFromPlayerID = function() return 7 end }
local sends = 0
DealManager = {
	HasPendingDeal = function() return waiting end,
	ClearWorkingDeal = function() end,
	GetWorkingDeal = function()
		return { AddItemOfType = function() return item end, Validate = function() end,
			IsValid = function() return true end, Items = rows({item}) }
	end,
	SendWorkingDeal = function() sends = sends + 1 end,
}
DiplomacyManager = { FindOpenSessionID = function() return nil end }
CivvisTrade.pending = {}
local player = {
	GetDiplomacy = function()
		return { HasMet = function() return true end, IsAtWarWith = function() return false end }
	end,
	GetTreasury = function() return { GetGoldBalance = function() return 500 end } end,
}
local function gift(subject, verb)
	frames.contact = nil
	return applyOrder(player, 7, { kind = "aid_gift", subject = tostring(subject), verb = verb or "TRIBUTE", x = "80" }, 60)
end
check("the gift is sent", (gift(11)), true)
check("one deal goes out", sends, 1)
check("a Neutral rival's gift asks for a frame", frames.contact and frames.contact.subject, 11)
frames.strikes, frames.revealed, frames.movers, frames.requested = 0, 0, 0, false
frames.current = 4
check("the frame may be one past a mission's", frames.why(), "contact")
frames.current = 5
check("and no further", frames.why(), nil)
frames.current = 1
waiting = true
check("the frame waits for the gift's answer", frames.contactWaits(7), true)
waiting = false
check("and opens once it is in", frames.contactWaits(7), false)
-- A gift with our borders in it opens a session, registered before the engine
-- shows it: the friendship's frame waits for that too.
frames.contact = { subject = 11, polls = 0, gift = true, turn = 60 }
CivvisTrade.sessions[11] = { kind = "borders", turn = 60 }
check("the frame waits for the borders session", frames.contactWaits(7), true)
local clock, at = rawget(_G, "CivvisClock"), 100
local realNow = clock.now
clock.now = function() return at end
frames.contact.since = nil
frames.contactWaits(7)
at = 105
check("up to six seconds", frames.contactWaits(7), true)
at = 106
check("and no longer", frames.contactWaits(7), false)
clock.now = realNow
frames.contact.since = nil
CivvisTrade.sessions[11].turn = 59
check("not for an earlier turn's", frames.contactWaits(7), false)
CivvisTrade.sessions[11] = nil
check("and opens once it closes", frames.contactWaits(7), false)
frames.contact = { subject = 11, polls = 0 }
frames.current = 4
check("a mission's own frame keeps its cap", frames.why(), nil)
mood = 2
gift(12)
check("an Unfriendly rival's gift asks for none", frames.contact, nil)
mood = 0
gift(13, "EMERGENCY_SEND_AID")
check("an Aid gift asks for none", frames.contact, nil)
CivvisControlConfig.FriendshipAsksNeutral = nil
gift(14)
check("nor does any with the ask switched off", frames.contact, nil)

if failures > 0 then
	print(failures .. " failures")
	os.exit(1)
end
print("friend_price_test: all good")
