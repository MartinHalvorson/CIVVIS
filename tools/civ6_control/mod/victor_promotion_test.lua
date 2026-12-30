-- Drive the shipped governor export. No title is spent by asking whether
-- the button on GovernorDetailsPanel.lua:186 would be enabled.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a")
file:close()
local block = assert(source:match("(local governor_points, governor_points_spent, governor_roster = .-)local holyCity,"))
local read = assert(loadstring(block .. "\nreturn governor_roster"))
local defender = { GovernorType = "GOVERNOR_THE_DEFENDER", Hash = 271 }
local promotion = { GovernorPromotionType = "GOVERNOR_PROMOTION_EMBRASURE", Hash = 951 }
local governor = {
	GetType = function() return 1 end,
	HasPromotion = function() return false end,
	GetAssignedCity = function() return nil end,
	IsEstablished = function() return true end,
	GetTurnsOnSite = function() return 4 end,
	GetTurnsToEstablish = function() return 3 end,
	GetNeutralizedTurns = function() return 0 end,
}
local queries, answer, spent = 0, true, 2
local manager = {
	GetGovernorPoints = function() return 3 end,
	GetGovernorPointsSpent = function() return spent end,
	GetGovernorList = function() return true, { governor } end,
	CanEarnPromotion = function(_, who, what)
		queries = queries + 1
		if who ~= defender.Hash or what ~= promotion.Hash then error("wrong hashes") end
		if answer == "throws" then error("not available") end
		return answer
	end,
}
local env = {
	player = { GetGovernors = function() return manager end },
	try = function(fn, fallback)
		local ok, v = pcall(fn)
		if ok then return v end
		return fallback
	end,
	CivvisK = { guard = function(fn) fn() end },
	GameInfo = {
		Governors = { [1] = defender },
		GovernorPromotions = { GOVERNOR_PROMOTION_EMBRASURE = promotion },
		GovernorPromotionSets = function() return function() end end,
	},
}
setfenv(read, setmetatable(env, { __index = _G }))
local function exported()
	local roster = read()
	assert(#roster == 1 and roster[1].established)
	return roster[1].can_earn_embrasure
end
assert(exported() == true)
answer = false
assert(exported() == false)
answer = "throws"
assert(exported() == nil)
answer = 1
assert(exported() == nil)
assert(queries == 4)
answer = true
spent = 3
assert(exported() == nil)
spent = 2
defender.GovernorType = "GOVERNOR_THE_EDUCATOR"
assert(exported() == nil)
assert(queries == 4)
-- Harmony in Diversity makes Provision the ability Magnus starts with. The planner drops only the
-- shipped one by name, so what he holds is told in full, whatever the row calls it.
defender.GovernorType = "GOVERNOR_THE_RESOURCE_MANAGER"
local rows, sets = {}, {}
for name, base in pairs({ GROUNDBREAKER = 0, EXPEDITION = 1, SURPLUS_LOGISTICS = true, INDUSTRIALIST = 0 }) do
	rows[name] = { GovernorPromotionType = name, Hash = name, BaseAbility = base }
	sets[#sets + 1] = { GovernorType = defender.GovernorType, GovernorPromotion = name }
end
env.GameInfo.GovernorPromotions = rows
env.GameInfo.GovernorPromotionSets = function()
	local i = 0
	return function() i = i + 1; return sets[i] end
end
governor.HasPromotion = function(_, hash) return hash ~= "INDUSTRIALIST" end
assert(table.concat(read()[1].promotions, " ") == "EXPEDITION GROUNDBREAKER SURPLUS_LOGISTICS")
print("Governor promotion checks passed")
