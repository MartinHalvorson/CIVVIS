-- Exercise the real order dispatcher without a running game.
-- Run with lua5.1 tools/civ6_control/mod/tactical_commands_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local stub = {}
setmetatable(stub, { __index = function() return stub end, __call = function() return stub end })
setmetatable(_G, { __index = function() return stub end })
CivvisControlConfig = { StrikePreview = false, CapMovesToReach = false }
Automation = { Log = function() end }
Game = { GetLocalPlayer = function() return 0 end, GetCurrentGameTurn = function() return 30 end }
UnitCommandTypes = { PARAM_X = "command_x", PARAM_Y = "command_y" }
UnitOperationTypes = { PARAM_X = "op_x", PARAM_Y = "op_y" }
UnitOperationResults = { ROUTE_TYPE = "route" }
OperationResultsTypes = { NO_TARGETS = 15 }
local commands = {
	UNITCOMMAND_PRIORITY_TARGET = { Hash = 101 },
	UNITCOMMAND_PARADROP = { Hash = 102 },
	UNITCOMMAND_PLUNDER_TRADE_ROUTE = { Hash = 103 },
	UNITCOMMAND_MOVE_JUMP = { Hash = 105 },
}
GameInfo = { UnitCommands = commands, UnitOperations = {
	UNITOPERATION_BUILD_ROUTE = { Hash = 104 },
	UNITOPERATION_PILLAGE_ROUTE = { Hash = 106 },
	UNITOPERATION_REPAIR_ROUTE = { Hash = 107 },
	UNITOPERATION_REMOVE_IMPROVEMENT = { Hash = 108 },
}, Improvements = {
	[0] = { ImprovementType = "IMPROVEMENT_FARM" },
	[1] = { ImprovementType = "IMPROVEMENT_MINE" },
} }
local actor = {
	GetID = function() return 45 end,
	GetComponentID = function() return 450 end,
	GetX = function() return 7 end,
	GetY = function() return 5 end,
}
local allowed, war, gate, sent, operations = true, {}, nil, nil, 0
UnitManager = {
	GetUnit = function(pid, id) if pid == 0 and id == 45 then return actor end end,
	CanStartCommand = function(...)
		gate = { n = select("#", ...), ... }
		return allowed
	end,
	RequestCommand = function(...) sent = { n = select("#", ...), ... } end,
	CanStartOperation = function() operations = operations + 1 end,
	RequestOperation = function() operations = operations + 1 end,
}
CombatManager = { IsAttackChangeWarState = function(id, x, y)
	if id == 450 and x == 7 and y == 5 then return war end
end }
assert(loadfile(here .. "/CivvisControlAgent.lua"))()
CivvisResolveActions()
local function issue(verb, outcome, reason, x, y)
	gate, sent = nil, nil
	local row = { kind = "unit", subject = 45, verb = verb, x = x, y = y }
	local ok, why = CivvisApplyOrder(stub, 0, row, 30)
	assert(ok == outcome and why == reason, verb .. " returned " .. tostring(ok) .. " " .. tostring(why))
	assert((sent ~= nil) == outcome and operations == 0)
end

-- The two WorldInput expansions pass the same coordinates to both calls.
for _, verb in ipairs({ "PRIORITY_TARGET", "PARADROP", "MOVE_JUMP" }) do
	local hash = commands["UNITCOMMAND_" .. verb].Hash
	issue(verb, true, verb, 9, 4)
	assert(gate.n == 3 and gate[1] == actor and gate[2] == hash)
	assert(gate[3].command_x == 9 and gate[3].command_y == 4)
	assert(sent.n == 3 and sent[1] == actor and sent[2] == hash and sent[3] == gate[3])
end
-- UnitPanel.lua passes no third argument, even an empty parameters table.
issue("PLUNDER_TRADE_ROUTE", true, "PLUNDER_TRADE_ROUTE", 7, 5)
assert(gate.n == 4 and gate[1] == actor and gate[2] == 103 and gate[3] == false and gate[4] == true)
assert(sent.n == 2 and sent[1] == actor and sent[2] == 103)
issue("PLUNDER_TRADE_ROUTE", false, "plunder_position_changed", 6, 5)
assert(not gate)
allowed = false
for _, verb in ipairs({ "PRIORITY_TARGET", "PARADROP", "MOVE_JUMP", "PLUNDER_TRADE_ROUTE" }) do
	issue(verb, false, "cannot_" .. verb, 7, 5)
	assert(gate)
	issue(verb, false, "no_plot_" .. verb, 7, nil)
	assert(not gate)
end
allowed, war = true, { 2 }
for _, verb in ipairs({ "PRIORITY_TARGET", "PLUNDER_TRADE_ROUTE" }) do
	issue(verb, false, "would_declare_war:2", 7, 5)
	assert(not gate)
end
commands.UNITCOMMAND_PARADROP, commands.UNITCOMMAND_PRIORITY_TARGET = nil, nil
commands.UNITCOMMAND_MOVE_JUMP = nil
CivvisResolveActions()
for _, verb in ipairs({ "PRIORITY_TARGET", "PARADROP", "MOVE_JUMP" }) do
	issue(verb, false, "unknown_cmd_" .. verb, 7, 5)
	assert(not gate)
end
for _, verb in ipairs({ "PARADROP", "MOVE_JUMP" }) do
	local expected = CivvisQueue.expectFor({ verb = verb, x = 9, y = 4 })
	assert(expected.x == 9 and expected.y == 4)
	assert(not CivvisQueue.isStrike({ verb = verb }))
end
assert(CivvisQueue.isStrike({ verb = "PRIORITY_TARGET" }))

-- UnitPanel_Expansion2.lua:161. BUILD_ROUTE can also spend a charge
-- building an ordinary road. Only act on a positive railroad offer.
local route, strict, available = "ROUTE_ANCIENT_ROAD", true, true
UnitManager.CanStartOperation = function(...)
	local unit, hash, empty, visible, results = ...
	assert(unit == actor and hash == 104 and empty == nil)
	-- On a real Engineer with Steam Power the visibility query returns
	-- true, nil. Only the availability query reports the actual route.
	if select("#", ...) == 4 and visible == true then return true, nil end
	assert(select("#", ...) == 5 and visible == false)
	if results == OperationResultsTypes.NO_TARGETS then
		return available, route and {route = route}
	end
	return results == false and strict
end
UnitManager.RequestOperation = function(...) sent = { n = select("#", ...), ... } end
issue("BUILD_RAILROAD", false, "no_railroad_offered", 7, 5)
route = nil
issue("BUILD_RAILROAD", false, "no_railroad_offered", 7, 5)
route = "ROUTE_RAILROAD"
available = false
issue("BUILD_RAILROAD", false, "no_railroad_offered", 7, 5)
available = true
issue("BUILD_RAILROAD", false, "railroad_position_changed", 6, 5)
strict = false
issue("BUILD_RAILROAD", false, "cannot_BUILD_RAILROAD", 7, 5)
strict = true
issue("BUILD_RAILROAD", true, "BUILD_RAILROAD", 7, 5)
assert(sent.n == 2 and sent[1] == actor and sent[2] == 104)
-- BUILD_ROUTE offers just one type. A stale railroad request must not
-- spend a charge. A road request must not silently take the rail offer.
issue("BUILD_ROAD", false, "no_road_offered", 7, 5)
for _, name in ipairs({"ROUTE_ANCIENT_ROAD", "ROUTE_MEDIEVAL_ROAD", "ROUTE_INDUSTRIAL_ROAD", "ROUTE_MODERN_ROAD"}) do
	route = name
	issue("BUILD_ROAD", true, "BUILD_ROAD", 7, 5)
	assert(sent.n == 2 and sent[1] == actor and sent[2] == 104)
end
issue("BUILD_ROUTE", false, "route_unspecified", 7, 5)
issue("BUILD_ROAD", false, "road_position_changed", 6, 5)
issue("BUILD_ROAD", false, "road_position_changed")
route = "ROUTE_CUSTOM"
issue("BUILD_ROAD", false, "no_road_offered", 7, 5)
route = nil
issue("BUILD_ROAD", false, "no_road_offered", 7, 5)
UnitOperationResults = {}
issue("BUILD_ROAD", false, "no_road_operation", 7, 5)
issue("BUILD_RAILROAD", false, "no_railroad_operation", 7, 5)

local current = 0
Map = { GetPlot = function(x, y)
	assert(x == 7 and y == 5)
	return { GetImprovementType = function() return current end }
end }
local remove = "REMOVE_IMPROVEMENT:IMPROVEMENT_FARM"
for _, work in ipairs({{"PILLAGE_ROUTE", 106}, {"REPAIR_ROUTE", 107}, {remove, 108}}) do
	local verb, op = work[1], work[2]
	UnitManager.CanStartOperation = function(unit, hash, params, visible, result)
		assert(unit == actor and hash == op and params == nil and visible == false and result == false)
		return strict
	end
	issue(verb, false, "work_position_changed", 8, 5)
	issue(verb, false, "work_position_changed")
	strict = false
	issue(verb, false, "cannot_" .. verb, 7, 5)
	strict = true
	issue(verb, true, verb, 7, 5)
	assert(sent.n == 2 and sent[1] == actor and sent[2] == op)
end
current = 1
issue(remove, false, "improvement_changed", 7, 5)
current = -1
issue(remove, false, "improvement_changed", 7, 5)
issue("REMOVE_IMPROVEMENT", false, "improvement_changed", 7, 5)
print("Tactical unit commands passed")
