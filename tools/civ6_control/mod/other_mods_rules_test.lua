-- Rules that another mod changed, as the agent tells and orders them:
--   1. a governor mod that has Better Balanced Game's governors and nothing else of it
--      (AfireBao's Governors) is stock Gathering Storm to the planner;
--   2. a promotion a mod took from a governor is not asked for all game: the title goes to
--      the lowest one that governor can have, or else another governor of the seat. A stock
--      governor gets what was asked, or no.
-- Run: lua5.1 tools/civ6_control/mod/other_mods_rules_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local handle = {}
setmetatable(handle, { __index = function() return handle end, __call = function() return handle end,
	__newindex = function() end })
local function each(list)
	return setmetatable({}, { __index = list, __call = function()
		local i = 0
		return function() i = i + 1; return list[i] end
	end })
end
local info, told, asked = setmetatable({}, { __index = function() return each({}) end }), {}, {}
local env = {
	ExposedMembers = {}, print = function() end, GameInfo = info,
	CivvisControlConfig = { SoloSeat = true, SoloEmbedded = true, Hotseat = true, HotseatSeat = 3, Survey = true },
	Game = { GetLocalPlayer = function() return 0 end, GetCurrentGameTurn = function() return 40 end,
		GetMaxGameTurns = function() return 250 end },
	GameConfiguration = { GetValue = function() end },
	PlayerOperations = { PARAM_GOVERNOR_TYPE = "who", PARAM_GOVERNOR_PROMOTION_TYPE = "what", PROMOTE_GOVERNOR = "promote" },
	UI = setmetatable({ RequestPlayerOperation = function(pid, kind, params)
		if kind == "promote" then asked[#asked + 1] = { pid = pid, who = params.who, what = params.what } end
	end }, { __index = function() return handle end }),
	Modding = { IsModActive = function(id) return id == rawget(_G, "ACTIVE") end },
}
env._G = env
setmetatable(env, { __index = function(_, key)
	if key == "CivvisApplyOrder" then return nil end
	local own = rawget(_G, key)
	if own ~= nil then return own end
	return handle
end })
setfenv(assert(loadfile(here .. "/CivvisSoloSeat.lua")), env)()
env.CivvisSolo.channel = { emit = function(kind, payload) told[kind] = payload end, live = function() return true end }
setfenv(assert(loadfile(here .. "/CivvisControlAgent.lua")), env)()

-- 1. Which rules.
local BBG = "cb84075d-5007-4207-b662-c35a5f7be260"
local function rules(active, promotion, policy)
	ACTIVE = active
	info.GovernorPromotions = promotion and { BBG_AGRICULTURE_PROMOTION = {} } or {}
	info.Policies = each({ { PolicyType = "POLICY_SURVEY" }, policy and { PolicyType = "BBG_POLICY_NAVAL_GUILDS" } or nil })
	env.CivvisSurvey()
	return told.seat.bbg
end
assert(rules(BBG, true, true) == true, "BBG")
assert(rules(nil, true, true) == true, "a build of BBG under another id")
assert(rules(nil, true, false) == nil, "a governor mod is not BBG")
assert(rules(nil, false, false) == nil, "nor is the stock game")
ACTIVE = nil

-- 2. Which promotion.
local function promotion(index, name, level)
	return { Index = index, Hash = 1000 + index, GovernorPromotionType = name, Level = level }
end
local rows = { promotion(1, "LAND_ACQUISITION", 0), promotion(2, "HARBORMASTER", 1), promotion(3, "TAX_COLLECTOR", 2),
	promotion(4, "CONTRACTOR", 3), promotion(5, "FREE_TRADE_ZONE", 3), promotion(6, "LIBRARIAN", 1) }
info.GovernorPromotions = {}
for _, row in ipairs(rows) do info.GovernorPromotions[row.GovernorPromotionType] = row end
local merchant = { Index = 7, Hash = 77, GovernorType = "GOVERNOR_THE_MERCHANT" }
local educator = { Index = 8, Hash = 88, GovernorType = "GOVERNOR_THE_EDUCATOR" }
info.Governors = { GOVERNOR_THE_MERCHANT = merchant, GOVERNOR_THE_EDUCATOR = educator, [7] = merchant, [8] = educator }
local function sets(...)
	local list = { { GovernorType = "GOVERNOR_THE_EDUCATOR", GovernorPromotion = "LIBRARIAN" } }
	for _, name in ipairs({ ... }) do list[#list + 1] = { GovernorType = "GOVERNOR_THE_MERCHANT", GovernorPromotion = name } end
	info.GovernorPromotionSets = each(list)
end
local open, held = {}, { 7 }
local player = { GetGovernors = function() return {
	GetGovernorList = function()
		local list = {}
		for i, index in ipairs(held) do list[i] = { GetType = function() return index end } end
		return true, list
	end,
	CanEarnPromotion = function(_, who, what)
		assert((what == 1006) == (who == 88), "asked of the governor it belongs to")
		return open[what] == true
	end,
} end }
local function promote(name, ...)
	open, asked = {}, {}
	for _, index in ipairs({ ... }) do open[1000 + index] = true end
	local ok, why = env.CivvisApplyOrder(player, 3, { kind = "governor_promote", subject = 0,
		verb = "GOVERNOR_THE_MERCHANT," .. name }, 40)
	assert(#asked == (ok and 1 or 0))
	assert(not ok or (asked[1].pid == 3 and asked[1].who == (asked[1].what == 6 and 8 or 7)))
	return ok and asked[1].what or why
end
sets("LAND_ACQUISITION", "FREE_TRADE_ZONE", "TAX_COLLECTOR", "HARBORMASTER")
assert(promote("TAX_COLLECTOR", 2, 3) == 3, "one they have is taken as asked")
assert(promote("TAX_COLLECTOR", 2) == "governor_promotion_unavailable", "and refused as before when it is not open")
assert(promote("CONTRACTOR", 1, 3, 5) == 3, "one the mod took away: the lowest open, never the base ability")
assert(promote("CONTRACTOR", 5) == 5)
assert(promote("CONTRACTOR", 6) == "governor_promotion_unavailable", "nobody else is appointed")
held = { 7, 8 }
assert(promote("CONTRACTOR", 5, 6) == 5, "their own first")
assert(promote("CONTRACTOR", 6) == 6, "then another governor's")
assert(promote("TAX_COLLECTOR", 6) == "governor_promotion_unavailable", "but not for one they have")
assert(promote("CONTRACTOR") == "governor_promotion_unavailable", "and nothing without a title")
assert(promote("SUBSIDIES", 2, 6) == 2, "one that is gone from the game")
held = {}
assert(promote("SUBSIDIES", 6) == "unknown_SUBSIDIES")
assert(promote("SUBSIDIES") == "unknown_SUBSIDIES")
info.GovernorPromotionSets = nil
assert(promote("CONTRACTOR", 4) == 4, "a host that cannot say changes nothing")
print("other mods' rules: passed")
