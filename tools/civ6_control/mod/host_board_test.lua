-- The host-grounded board: a MOVE_TO is this turn's leg, and queued paths on
-- combat units are cancelled at turn start.
--
-- ⚠ Loads the SHIPPED `CivvisControlAgent.lua` and drives its own `applyOrders`,
-- `CivvisBoard` and `CivvisQueue` against a fake host whose pathfinder answers
-- `GetMoveToPathEx` with plots and per-plot turns the way WorldInput.lua reads
-- them.
--
-- What is checked:
--   1. a path that lands this turn is not capped;
--   2. a two-turn path is sent as its first turn's leg, the row is rewritten
--      so the queue expects the capped plot, and `move_capped` is emitted;
--   3. a path whose first step is already next turn is refused by name;
--   4. a one-entry no-route path is refused instead of being sent to the host;
--   5. a melee ATTACK is never capped;
--   6. an explicit opt-out leaves the two capped paths alone;
--   7. a matching explicit guard keeps pace with the setter;
--   8. a missing guard row is synthesized before a one-step setter move;
--   9. an unreachable or differently-targeted guard remains untouched;
--  10. queued paths: combat units are cancelled, civilians are not, and the
--      count is reported;
--  11. a refused settler move cannot draw its guard into a synthetic move;
--  12. the `orders` event carries the cap and shadow counters.
--  13. a rows-less asynchronous watch releases when the host lands the unit
--      on a different plot, so the brain can re-plan from the actual board.
--  14. an unguarded settler will not step into the measured two-plot reach of
--      a visible barbarian scout; any settler leg reachable by a visible
--      barbarian combat unit is held even with a synchronized single escort,
--      while invisible, distant, and proven-scout-escort cases retain ordinary
--      movement.
--  15. A co-located combat escort queued in an earlier frame stays with an
--      exposed Settler until the later Settler safety row is actuated.
--  16. An exposed Settler can retreat two host-reachable hexes when every
--      adjacent escape is covered.
--  17. A Builder cannot enter visible barbarian capture reach without a
--      proven escort; an exposed travelling Builder gets the same bounded
--      escape treatment, and a safe escort preserves the move.
--  18. A civilian cannot enter an active forest/jungle fire tile, while a
--      burnt tile remains legal and combat units keep ordinary movement.
--  19. An exact one-step MOVE_TO + FOUND_CITY shelter hand-off bypasses the
--      raider hold only with host-proven movement left after arrival.
--  20. Our own city is shelter: a civilian leg into it is never held, an
--      escape may end in it, and a Settler standing in it is not exposed.
--      A rival's city is not shelter.
--  21. A guard that shares the leg and keeps a quarter of its health through the
--      worst the barbarians in reach can do carries its Settler past them.
--  22. A barbarian with two moves cannot cross a two-move first tile on its
--      way to a civilian. Check the other approach and any host path first.
--
-- Run: lua5.1 tools/civ6_control/mod/host_board_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end

local EXPORTS = { CivvisApplyOrders = true, CivvisQueue = true, CivvisResolveActions = true,
                  CivvisBoard = true, CivvisApplyOrder = true }
local LOG = {}
Automation = { Log = function(line) LOG[#LOG + 1] = line end }
UnitOperationTypes = { PARAM_X = "x", PARAM_Y = "y" }
UnitCommandTypes = {}
DirectionTypes = {
	DIRECTION_WEST = "west", DIRECTION_EAST = "east",
	DIRECTION_NORTHWEST = "northwest", DIRECTION_NORTHEAST = "northeast",
	DIRECTION_SOUTHWEST = "southwest", DIRECTION_SOUTHEAST = "southeast",
}
-- Plot index = y * 100 + x on this fake map.
local function plotIndex(x, y) return y * 100 + x end
local featurePlots = {}
local terrainPlots = {}
local movementCosts = {}
Map = {
	GetPlotDistance = function(x1, y1, x2, y2) return math.max(math.abs(x1 - x2), math.abs(y1 - y2)) end,
	GetPlot = function(x, y)
		local terrain = terrainPlots[plotIndex(x, y)]
		if terrain ~= nil then return terrain end
		local feature = featurePlots[plotIndex(x, y)]
		if feature == nil then return nil end
		return { GetFeatureType = function() return feature end }
	end,
	GetAdjacentPlot = function(x, y, direction)
		local dx, dy = 0, 0
		if direction == DirectionTypes.DIRECTION_WEST then dx = -1
		elseif direction == DirectionTypes.DIRECTION_EAST then dx = 1
		elseif direction == DirectionTypes.DIRECTION_NORTHWEST then dy = -1
		elseif direction == DirectionTypes.DIRECTION_NORTHEAST then dx, dy = 1, -1
		elseif direction == DirectionTypes.DIRECTION_SOUTHWEST then dx, dy = -1, 1
		elseif direction == DirectionTypes.DIRECTION_SOUTHEAST then dy = 1 end
		return { GetX = function() return x + dx end, GetY = function() return y + dy end }
	end,
	GetPlotIndex = function(x, y) return plotIndex(x, y) end,
	GetPlotByIndex = function(index)
		return {
			GetX = function() return index % 100 end,
			GetY = function() return math.floor(index / 100) end,
			GetMovementCost = function() return movementCosts[index] or 1 end,
		}
	end,
}
-- Combat, RangedCombat, Range and BaseMoves as the game's Units table has them,
-- filled in only by the cases that weigh a guard against its raiders.
local REAL_STRENGTH = {}
GameInfo = setmetatable({}, { __index = function(_, k)
	if k == "UnitOperations" or k == "UnitCommands" then
		return setmetatable({}, { __index = function(_, name) return { Hash = name } end })
	end
	if k == "Units" then
		return setmetatable({}, { __index = function(_, name)
			if name == "UNIT_GALLEY" then
				return { UnitType = name, Combat = 30, RangedCombat = 0, BaseMoves = 3, Domain = "DOMAIN_SEA" }
			end
			if name == "UNIT_CARAVEL" then
				return { UnitType = name, Combat = 55, RangedCombat = 0, BaseMoves = 4, Domain = "DOMAIN_SEA" }
			end
			if name == "UNIT_QUADRIREME" then
				return { UnitType = name, Combat = 20, RangedCombat = 25, Range = 1,
					BaseMoves = 3, Domain = "DOMAIN_SEA", PromotionClass = "PROMOTION_CLASS_NAVAL_RANGED" }
			end
			if name == "UNIT_MISSIONARY" or name == "UNIT_APOSTLE" or name == "UNIT_GURU" or name == "UNIT_INQUISITOR" then
				return { UnitType = name, Combat = 0, RangedCombat = 0, ReligiousStrength = 100,
					FormationClass = "FORMATION_CLASS_CIVILIAN" }
			end

			if name == "UNIT_SETTLER" or name == "UNIT_BUILDER" or name == "UNIT_TRADER" then
				return { UnitType = name, Combat = 0, RangedCombat = 0 }
			end
			local real = REAL_STRENGTH[name]
			if real ~= nil then
				return { UnitType = name, Combat = real[1], RangedCombat = real[2], Range = real[3],
					BaseMoves = real[4], Domain = "DOMAIN_LAND", PromotionClass = real[5] }
			end
			return { UnitType = name, Combat = 20, RangedCombat = 0 }
		end })
	end
	if k == "Districts" then
		return { [0] = { DistrictType = "DISTRICT_CITY_CENTER" }, [4] = { DistrictType = "DISTRICT_HOLY_SITE" },
			[5] = { DistrictType = "DISTRICT_CANAL" }, [6] = { DistrictType = "DISTRICT_WONDER" } }
	end
	if k == "Features" then
		return setmetatable({}, { __index = function(_, index)
			if index == 1 then return { FeatureType = "FEATURE_BURNING_FOREST" } end
			if index == 2 then return { FeatureType = "FEATURE_BURNING_JUNGLE" } end
			if index == 3 then return { FeatureType = "FEATURE_BURNT_FOREST" } end
			return nil
		end })
	end
	if k == "UnitAbilities" then
		return { ABILITY_COASTAL_RAID = { UnitAbilityType = "ABILITY_COASTAL_RAID" },
			ABILITY_MELEE_COASTAL_RAID = { UnitAbilityType = "ABILITY_MELEE_COASTAL_RAID" },
			ABILITY_TEST_PASSIVE = { UnitAbilityType = "ABILITY_TEST_PASSIVE" },
			ABILITY_ANTI_SPEAR = { UnitAbilityType = "ABILITY_ANTI_SPEAR" },
			ABILITY_ANTI_CAVALRY = { UnitAbilityType = "ABILITY_ANTI_CAVALRY" },
			ABILITY_RANGED_ATTACK_DISTRICT_DEBUFF = { UnitAbilityType = "ABILITY_RANGED_ATTACK_DISTRICT_DEBUFF" } }
	end
	if k == "UnitAbilityModifiers" then
		return function()
			local links = {
				{ UnitAbilityType = "ABILITY_COASTAL_RAID", ModifierId = "TEST_COASTAL_RAID_MODIFIER" },
				{ UnitAbilityType = "ABILITY_MELEE_COASTAL_RAID", ModifierId = "TEST_COASTAL_RAID_MODIFIER" },
				{ UnitAbilityType = "ABILITY_TEST_PASSIVE", ModifierId = "TEST_PASSIVE_MODIFIER" },
			}
			local index = 0
			return function() index = index + 1; return links[index] end
		end
	end
	if k == "Routes" then
		return function()
			local costs, index = { 1, 1, 0.75, 0.5, 0.25 }, 0
			return function() index = index + 1; return costs[index] and { MovementCost = costs[index] } end
		end
	end
	if k == "Modifiers" then
		return { TEST_COASTAL_RAID_MODIFIER = { ModifierType = "MODIFIER_UNIT_ADJUST_RAIDING" },
			TEST_PASSIVE_MODIFIER = { ModifierType = "MODIFIER_UNIT_ADJUST_MOVEMENT" } }
	end
	return stub()
end })
rawset(_G, "CivvisControlConfig", {})
setmetatable(_G, { __index = function(_, k)
	if EXPORTS[k] then return rawget(_G, k) end
	return stub()
end })

local host = { units = {}, cities = {}, barbarians = {}, hidden = {}, ops = {}, cmds = {},
               paths = {}, queued = {}, blocked = {}, pathReads = {}, abilityReads = {} }
local PID = 0
local function unitObject(u)
	return {
		GetID = function() return u.id end,
		GetX = function() return u.x end,
		GetY = function() return u.y end,
		GetBuildCharges = function() return u.charges end,
		GetMovesRemaining = function() return u.moves end,
		GetMaxMoves = function() return u.max_moves end,
		GetExperience = function() return { GetLevel = function() return u.level end } end,
		IsEmbarked = function() return u.embarked end,
		GetUnitType = function() return u.kind end,
		GetType = function() return u.kind end,
		GetAbility = function() return { GetAbilities = function()
			host.abilityReads[u.id] = (host.abilityReads[u.id] or 0) + 1
			if u.ability_unknown then return nil end
			return u.abilities or {}
		end } end,
		GetDamage = function() return u.damage or 0 end,
		GetMaxDamage = function() return u.max_damage end,
		GetGreatPerson = function() return nil end,
		GetFortifyTurns = function() return 0 end,
		GetFormationUnitCount = function()
			if u.formation_unknown then return nil end
			return u.formation_count or 1
		end,
	}
end
local function cityObject(c)
	return {
		GetX = function() return c.x end,
		GetY = function() return c.y end,
	}
end
UnitManager = {
	GetUnit = function(pid, id)
		local u = host.units[id]
		if u == nil or u.gone then return nil end
		return unitObject(u)
	end,
	CanStartOperation = function(unit, hash)
		local u = host.units[unit.GetID()]
		return not host.blocked[unit.GetID()]
			and (hash ~= "UNITOPERATION_FOUND_CITY" or u.moves > 0)
	end,
	RequestOperation = function(unit, hash, params)
		local u = host.units[unit.GetID()]
		host.ops[#host.ops + 1] = { id = u.id, op = hash, x = params and params.x, y = params and params.y }
		if hash == "UNITOPERATION_MOVE_TO" then u.pendingX, u.pendingY = params.x, params.y end
	end,
	CanStartCommand = function() return true end,
	RequestCommand = function(unit, hash) host.cmds[#host.cmds + 1] = { id = unit.GetID(), cmd = hash } end,
	-- The fake pathfinder: `host.paths[unitId .. ":" .. destIndex]` = { plots = {...}, turns = {...} }.
	GetMoveToPathEx = function(unit, index)
		local key = unit.GetID() .. ":" .. index
		host.pathReads[key] = (host.pathReads[key] or 0) + 1
		return host.paths[key]
	end,
	GetQueuedDestination = function(unit) return host.queued[unit.GetID()] end,
}
function host.arrive(id)
	local u = host.units[id]
	if u.pendingX ~= nil then
		u.x, u.y = u.pendingX, u.pendingY
		u.moves = math.max(0, u.moves - (movementCosts[plotIndex(u.x, u.y)] or 1))
		u.pendingX, u.pendingY = nil, nil
	end
end
local function members(list)
	return function()
		local i = 0
		return function()
			i = i + 1
			if list[i] == nil then return nil end
			return i, list[i]
		end
	end
end
local player = setmetatable({
	GetUnits = function()
		local objs = {}
		for _, u in pairs(host.units) do if not u.gone then objs[#objs + 1] = unitObject(u) end end
		table.sort(objs, function(a, b) return a.GetID() < b.GetID() end)
		return { Members = members(objs) }
	end,
	GetCities = function()
		local objs = {}
		for _, c in pairs(host.cities) do objs[#objs + 1] = cityObject(c) end
		return { Members = members(objs) }
	end,
	GetDiplomacy = function() return { IsAtWarWith = function() return false end } end,
	GetScore = function() return 0 end,
	GetTreasury = function() return { GetGoldBalance = function() return 0 end } end,
	IsTurnActive = function() return true end,
}, { __index = function() return stub() end })
Players = setmetatable({}, { __index = function(_, pid)
	if pid == PID then return player end
	return setmetatable({ IsBarbarian = function() return true end,
		GetUnits = function()
			local objs = {}
			for _, u in pairs(host.barbarians) do
				if not u.gone then objs[#objs + 1] = unitObject(u) end
			end
			table.sort(objs, function(a, b) return a.GetID() < b.GetID() end)
			return { Members = members(objs) }
		end,
		GetCities = function() return { Members = members({}) } end },
		{ __index = function() return stub() end })
end })
PlayerManager = { GetAliveIDs = function() return { PID, 63 } end, GetAliveMajorIDs = function() return { PID } end }
PlayersVisibility = setmetatable({}, { __index = function()
	return { IsVisible = function(_, x, y) return not host.hidden[x .. ":" .. y] end,
		IsUnitVisible = function(_, unit) return unit:GetID() ~= host.undetected end,
		IsRevealed = function() return true end }
end })
Game = { GetLocalPlayer = function() return PID end, GetCurrentGameTurn = function() return 7 end }

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtime_err = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtime_err))

local applyOrders = rawget(_G, "CivvisApplyOrders")
local board = rawget(_G, "CivvisBoard")
local queue = rawget(_G, "CivvisQueue")
local config = rawget(_G, "CivvisControlConfig")
rawget(_G, "CivvisResolveActions")()
assert(type(board) == "table", "CivvisBoard is not exported")

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", name, tostring(got)))
	end
end
local function ops(id)
	local out = {}
	for _, o in ipairs(host.ops) do
		if o.id == id then out[#out + 1] = o.op .. "@" .. tostring(o.x) .. "," .. tostring(o.y) end
	end
	return table.concat(out, ";")
end
local function lastEvent(kind)
	for i = #LOG, 1, -1 do
		if LOG[i]:find('"kind":"' .. kind .. '"', 1, true) then return LOG[i] end
	end
	return nil
end
local function has(line, needle) return line ~= nil and line:find(needle, 1, true) ~= nil end
local function row(subject, verb, x, y) return { kind = "unit", subject = subject, verb = verb, x = x, y = y } end
local function reset()
	host.undetected = nil
	host.units, host.cities, host.barbarians, host.hidden, host.ops, host.cmds, host.paths,
		host.queued, host.blocked, LOG = {}, {}, {}, {}, {}, {}, {}, {}, {}, {}
	host.pathReads, host.abilityReads = {}, {}
	featurePlots = {}
	terrainPlots = {}
	movementCosts = {}
	config.SettlerEscortCapSync = nil
	config.SettlerFoundingShelterHandoff = nil
	queue.reset(7); board.reset()
end

-- A galley can reach the current plot and the destination. The shore is out of reach.
do
	local frames = rawget(_G, "CivvisFrames")
	local original, reachable = frames.activeRival, UnitManager.GetReachableMovement
	UnitManager.GetReachableMovement = function() return {} end
	local function trial(label, expected, setup)
		reset()
		frames.activeRival = function(pid) return pid == PID end
		local unit = { id = 150, kind = "UNIT_MISSIONARY", x = 4, y = 6, moves = 5, embarked = true }
		local ship = { id = 151, kind = "UNIT_GALLEY", x = 6, y = 6, moves = 0 }
		host.units[150] = unit
		host.barbarians[151] = ship
		local leg = row(150, "MOVE_TO", 5, 6)
		leg.frame = 1
		local rows = { leg }
		for _, x in ipairs({ 2, 4, 5 }) do
			terrainPlots[plotIndex(x, 6)] = { IsWater = function() return true end, IsCity = function() return false end }
			host.paths["150:" .. plotIndex(x, 6)] = { plots = { plotIndex(4, 6), plotIndex(x, 6) }, turns = { 0, 1 } }
		end
		terrainPlots[plotIndex(2, 6)] = {
			IsWater = function() return false end, IsCity = function() return false end,
			GetDistrictType = function() return -1 end,
		}
		if setup then setup(unit, ship, rows) end
		board.holdVisibleBuilderCaptureLegs(PID, 181, rows)
		check("embarked " .. label, leg.x .. "," .. leg.y, expected and "2,6" or "5,6")
		check("embarked notice " .. label, lastEvent("spreader_escaped") ~= nil, expected)
	end
	trial("missionary", true)
	trial("apostle", true, function(u) u.kind = "UNIT_APOSTLE" end)
	trial("normal controller", false, function() frames.activeRival = original end)
	trial("opening move", false, function(u, s, rows) rows[1].frame = 0 end)
	trial("on land", false, function(u) u.embarked = false end)
	trial("unknown embarkation", false, function(u) u.embarked = nil end)
	trial("landing", false, function() terrainPlots[plotIndex(5, 6)].IsWater = function() return false end end)
	trial("destination unknown", false, function() terrainPlots[plotIndex(5, 6)] = nil end)
	trial("no escape", false, function() host.paths["150:" .. plotIndex(2, 6)] = nil end)
	trial("escape too late", false, function() host.paths["150:" .. plotIndex(2, 6)].turns[2] = 2 end)
	trial("unknown path", false, function() host.paths["150:" .. plotIndex(5, 6)] = nil end)
	trial("long crossing", false, function() host.paths["150:" .. plotIndex(5, 6)].turns[2] = 2 end)
	trial("fog", false, function() host.hidden["6:6"] = true end)
	trial("unexplored order", false, function()
		local blind = PlayersVisibility[PID]
		blind.IsRevealed = function() return false end
		host.hidden["5:6"] = true
		PlayersVisibility[PID] = blind
	end)
	PlayersVisibility[PID] = nil
	trial("undetected", false, function() host.undetected = 151 end)
	trial("land soldier", false, function(u, s) s.kind = "UNIT_WARRIOR" end)
	trial("distant ship", false, function(u, s) s.x = 7 end)
	trial("another raider", false, function()
		host.barbarians[152] = { id = 152, x = 1, y = 6, kind = "UNIT_GALLEY", moves = 0 }
	end)
	trial("landing out of sight", false, function() host.hidden["2:6"] = true end)
	trial("another water tile", false, function() terrainPlots[plotIndex(2, 6)].IsWater = function() return true end end)
	trial("unknown coast", false, function() terrainPlots[plotIndex(2, 6)] = nil end)
	trial("unknown district", false, function() terrainPlots[plotIndex(2, 6)].GetDistrictType = function() return nil end end)
	trial("land raider", false, function()
		host.barbarians[152] = { id = 152, x = 1, y = 6, kind = "UNIT_WARRIOR", moves = 0 }
	end)
	trial("ship with a land path", false, function()
		host.paths["151:" .. plotIndex(2, 6)] = { plots = { plotIndex(6, 6), plotIndex(2, 6) }, turns = { 0, 1 } }
	end)
	trial("formation", false, function(u) u.formation_count = 2 end)
	trial("unknown formation", false, function(u) u.formation_unknown = true end)
	trial("escort at start", false, function()
		host.units[154] = { id = 154, x = 4, y = 6, kind = "UNIT_GALLEY", moves = 3 }
	end)
	trial("escort at end", false, function()
		host.units[154] = { id = 154, x = 5, y = 6, kind = "UNIT_GALLEY", moves = 3 }
	end)
	trial("escort ordered", false, function(u, s, rows)
		host.units[154] = { id = 154, x = 5, y = 7, kind = "UNIT_GALLEY", moves = 3 }
		rows[2] = row(154, "MOVE_TO", 5, 6)
	end)
	-- A safe landing can be empty when the orders arrive, yet be taken
	-- by a friendly unit by the time the game starts this walk.
	local function coming(kind, first)
		return function(_, _, rows)
			host.units[154] = { id = 154, x = 2, y = 7, kind = kind, moves = 3 }
			table.insert(rows, first and 1 or 2, row(154, "MOVE_TO", 2, 6))
		end
	end
	trial("an Apostle is coming", false, coming("UNIT_APOSTLE", true))
	trial("a later Guru wants the shore", false, coming("UNIT_GURU", false))
	trial("an Inquisitor is already there", false, function()
		host.units[154] = { id = 154, x = 2, y = 6, kind = "UNIT_INQUISITOR", moves = 0 }
	end)
	trial("a Warrior can share", true, coming("UNIT_WARRIOR", true))
	trial("a Trader can share", true, coming("UNIT_TRADER", false))
	trial("a different plot is free", true, function(u, s, rows)
		coming("UNIT_MISSIONARY", false)(u, s, rows)
		rows[2].y = 5
	end)
	trial("a later non-movement order", true, function(u, s, rows)
		coming("UNIT_APOSTLE", false)(u, s, rows)
		rows[2].verb = "SPREAD_RELIGION"
	end)

	trial("spread this turn", false, function(u, s, rows) rows[2] = row(150, "SPREAD_RELIGION", 5, 7) end)
	trial("next leg", false, function(u, s, rows) rows[2] = row(150, "MOVE_TO", 5, 7) end)
	trial("military", false, function(u) u.kind = "UNIT_WARRIOR" end)
	frames.activeRival, UnitManager.GetReachableMovement = original, reachable
end

-- A real fishing order from (48,30) to (48,27) went ashore on (47,29).
-- The separate path to (49,28) stayed at sea via (48,29).
do
	local frames = rawget(_G, "CivvisFrames")
	local active, atIndex, adjacent = frames.activeRival, Map.GetPlotByIndex, Map.GetAdjacentPlot
	local info, arg = rawget(GameInfo, "Improvements"), UnitOperationTypes.PARAM_IMPROVEMENT_TYPE
	UnitOperationTypes.PARAM_IMPROVEMENT_TYPE = "work"
	rawset(GameInfo, "Improvements", { IMPROVEMENT_FISHING_BOATS = { Hash = 9 } })
	Map.GetPlotByIndex = function(id) return terrainPlots[id] or atIndex(id) end
	-- On the real odd row, (49,28) is adjacent to (48,27).
	Map.GetAdjacentPlot = function(x, y, direction)
		if x == 48 and y == 27 and direction == DirectionTypes.DIRECTION_SOUTHWEST then return atIndex(2849) end
		return adjacent(x, y, direction)
	end
	local id, fish = 10289187, "IMPROVE:IMPROVEMENT_FISHING_BOATS"
	local function setup()
		reset()
		frames.activeRival = function(p) return p == PID end
		local u = { id = id, kind = "UNIT_BUILDER", x = 48, y = 30, moves = 7, embarked = true, charges = 1 }
		host.units[id] = u
		for _, idx in ipairs({3048, 2947, 2948, 2848, 2849, 2748}) do
			local plot = atIndex(idx)
			plot.IsWater = function() return idx ~= 2947 end
			plot.GetOwner = function() return PID end
			plot.IsImpassable = function() return false end
			plot.GetImprovementType = function() return -1 end
			terrainPlots[idx] = plot
		end
		host.paths[id..":2748"] = {plots={3048,2947,2848,2748}, turns={0,1,1,1}}
		host.paths[id..":2848"] = {plots={3048,2947,2848}, turns={0,1,1}}
		host.paths[id..":2849"] = {plots={3048,2948,2849}, turns={0,1,1}}
		return { row(id, "MOVE_TO", 48, 27), row(id, fish, 48, 27) }, u
	end
	local first = "UNITOPERATION_MOVE_TO@49,28"
	local sent = first..";UNITOPERATION_MOVE_TO@48,27"
	local function land()
		host.arrive(id)
		for i = 1, 5 do queue.drain(player, PID, 7) end
	end
	local rows = setup()
	applyOrders(player, PID, 7, rows)
	check("fishing boats stay embarked", ops(id), first)
	check("water route keeps work tile", rows[2].y, 27)
	check("water approach named", lastEvent("fishing_approach") ~= nil, true)
	host.paths[id..":2748"] = {plots={2849,2748},turns={0,1}}
	land()
	check("last sea step after arriving", ops(id), sent)
	land()
	check("build only on the actual resource", ops(id), sent..";UNITOPERATION_BUILD_IMPROVEMENT@48,27")
	rows = setup()
	applyOrders(player, PID, 7, rows)
	host.paths[id..":2748"] = {plots={2849,2748},turns={0,2}}
	land()
	check("no work after changed path", ops(id), first)
	local function regular(name, change)
		local acts, u = setup()
		change(acts, u)
		applyOrders(player, PID, 7, acts)
		check(name, ops(id), "UNITOPERATION_MOVE_TO@48,27")
	end
	regular("leave control seats alone", function() frames.activeRival = active end)
	regular("normal water route", function() host.paths[id..":2748"].plots[2] = 2948 end)
	regular("no Fishing Boats order", function(list) list[2] = nil end)
	regular("another improvement", function(list) list[2].verb = "IMPROVE:IMPROVEMENT_MINE" end)
	regular("other work tile", function(list) list[2].x = 47 end)
	regular("other worker", function(list) list[2].subject = 18 end)
	regular("not embarked", function(_,u) u.embarked = false end)
	regular("escorted", function(_,u) u.formation_count = 2 end)
	regular("no charges", function(_,u) u.charges = 0 end)
	regular("no spare move", function(_,u) u.moves = 3 end)
	regular("fogged early step", function() host.hidden["48:29"] = true end)
	regular("unowned last step", function() terrainPlots[2748].GetOwner = function() return -1 end end)
	regular("occupied approach", function() host.units[1] = {id=1,x=49,y=28,moves=1,kind="UNIT_BUILDER"} end)
	regular("reserved approach", function(list) list[3] = row(1,"MOVE_TO",49,28) end)
	regular("second path also lands", function() host.paths[id..":2849"].plots[2] = 2947 end)
	regular("later path", function() host.paths[id..":2849"].turns[3] = 2 end)
	regular("missing path", function() host.paths[id..":2849"] = nil end)
	regular("missing water data", function() terrainPlots[2948].IsWater = nil end)
	check("missing water data is a normal fallback", lastEvent("agent_error"), nil)
	regular("unseen first shore", function() host.hidden["47:29"] = true end)
	regular("unseen destination", function() host.hidden["48:27"] = true end)
	regular("impassable approach", function() terrainPlots[2849].IsImpassable = function() return true end end)
	regular("impassable route", function() terrainPlots[2948].IsImpassable = function() return true end end)
	regular("unclaimed route", function() terrainPlots[2948].GetOwner = function() return 3 end end)
	regular("missing direct plots", function() host.paths[id..":2748"].plots = nil end)
	regular("missing approach plots", function() host.paths[id..":2849"].plots = nil end)
	regular("no charge readback", function(_,u) u.charges = nil end)
	regular("occupied sea step", function() host.units[1] = {id=1,x=48,y=29,moves=1,kind="UNIT_BUILDER"} end)
	regular("reserved sea step", function(list) list[3] = row(1,"MOVE_TO",48,29) end)
	local danger = board.hostilePlots
	for _, key in ipairs({"48,29","49,28","48,27","49,29"}) do
		regular("threat along route "..key, function() board.hostilePlots = function() return { [key] = true } end end)
	end
	board.hostilePlots = danger
	frames.activeRival, Map.GetPlotByIndex, Map.GetAdjacentPlot = active, atIndex, adjacent
	UnitOperationTypes.PARAM_IMPROVEMENT_TYPE = arg
	rawset(GameInfo, "Improvements", info)
end

-- Turn 186. Two Apostles fled different galleys toward a third
-- Apostle's destination. All three paths looked clear in isolation.
do
	reset()
	local frames = rawget(_G, "CivvisFrames")
	local original, reachable = frames.activeRival, UnitManager.GetReachableMovement
	frames.activeRival = function(pid) return pid == PID end
	local one, two, third = 4915216, 7995430, 6619163
	local a, b, c = row(one, "MOVE_TO", 32, 21), row(two, "MOVE_TO", 32, 19), row(third, "MOVE_TO", 36, 18)
	a.frame, b.frame, c.frame = 1, 1, 1
	host.barbarians[6160424] = {id = 6160424, x = 33, y = 22, kind = "UNIT_GALLEY", moves = 0}
	host.barbarians[3014658] = {id = 3014658, x = 33, y = 18, kind = "UNIT_GALLEY", moves = 0}
	host.units[third] = {id = third, x = 35, y = 18, kind = "UNIT_APOSTLE", moves = 3}
	local shore = { plotIndex(36, 18), plotIndex(36, 19), plotIndex(35, 14) }
	for _, index in ipairs(shore) do
		terrainPlots[index] = { IsWater = function() return false end,
			IsCity = function() return false end, GetDistrictType = function() return -1 end }
	end
	UnitManager.GetReachableMovement = function() return shore end
	for _, leg in ipairs({a, b}) do
		local id, y = leg.subject, leg == a and 21 or 20
		local origin, want = plotIndex(33, y), plotIndex(leg.x, leg.y)
		host.units[id] = { id = id, kind = "UNIT_APOSTLE", x = 33, y = y, moves = id == one and 5 or 6, embarked = true }
		terrainPlots[origin] = { IsWater = function() return true end }
		terrainPlots[want] = terrainPlots[origin]
		for _, dest in ipairs({want, unpack(shore)}) do
			host.paths[id .. ":" .. dest] = { plots = {origin, dest}, turns = {0, 1} }
		end
	end
	board.holdVisibleBuilderCaptureLegs(PID, 186, {a, c, b})
	check("retain the planned landing", plotIndex(c.x, c.y), shore[1])
	check("first retreat leaves the intended tile free", plotIndex(a.x, a.y), shore[2])
	check("second retreat also avoids the first", plotIndex(b.x, b.y), shore[3])
	frames.activeRival, UnitManager.GetReachableMovement = original, reachable
end

-- Turn 181 of a Single Player upgrade from v12. A galley moved to
-- the destination, then the Missionary disappeared before its next turn.
do
	reset()
	local frames = rawget(_G, "CivvisFrames")
	local original, reachable = frames.activeRival, UnitManager.GetReachableMovement
	frames.activeRival = function(pid) return pid == PID end
	local unit = 1638413
	host.units[unit] = { id = unit, kind = "UNIT_MISSIONARY", x = 49, y = 6, moves = 6, embarked = true }
	for id, p in pairs({ [4521998] = {48, 5}, [1507350] = {49, 8}, [2162720] = {48, 9}, [2883626] = {48, 7} }) do
		host.barbarians[id] = { id = id, kind = "UNIT_GALLEY", x = p[1], y = p[2], moves = 0 }
	end
	local function path(x, y, via)
		local dest = plotIndex(x, y)
		host.paths[unit .. ":" .. dest] = { plots = { plotIndex(49, 6), via, dest }, turns = { 1, 1, 1 } }
		return dest
	end
	terrainPlots[plotIndex(49, 6)] = { IsWater = function() return true end }
	local unsafe = path(47, 5, plotIndex(48, 6))
	terrainPlots[unsafe] = { IsWater = function() return true end }
	-- The host on this odd row counts (50,7) as adjacent to (50,8)
	-- and (51,8). Our fake map normally uses axial neighbors.
	local adjacent = Map.GetAdjacentPlot
	Map.GetAdjacentPlot = function(x, y, direction)
		if y == 7 and (direction == DirectionTypes.DIRECTION_SOUTHWEST or direction == DirectionTypes.DIRECTION_SOUTHEAST) then x = x + 1 end
		return adjacent(x, y, direction)
	end
	local landing = path(50, 7, plotIndex(50, 6))
	terrainPlots[landing] = {
		IsWater = function() return false end, IsCity = function() return false end,
		GetDistrictType = function() return -1 end,
	}
	-- The first trial ranked (44,7), then discarded it without
	-- checking (50,7). Reproduce the hidden tile at the front.
	local fog = path(44, 7, plotIndex(48, 6))
	host.hidden["44:7"] = true
	terrainPlots[fog] = terrainPlots[landing]
	UnitManager.GetReachableMovement = function() return { fog, unsafe, landing } end
	local leg = row(unit, "MOVE_TO", 47, 5)
	leg.frame = 1
	board.holdVisibleBuilderCaptureLegs(PID, 181, { leg })
	check("turn 181 disembarks", plotIndex(leg.x, leg.y), landing)
	check("turn 181 keeps the actor", leg.subject, unit)
	check("turn 181 keeps the order", leg.verb, "MOVE_TO")
	frames.activeRival, UnitManager.GetReachableMovement, Map.GetAdjacentPlot = original, reachable, adjacent
end

-- An Apostle crossing a line of galleys can land on the far shore
-- instead of going all the way back. Keep the old landing unless the
-- host proves both the path and the absence of a coastal raid.
do
	local frames = rawget(_G, "CivvisFrames")
	local original, reachable = frames.activeRival, UnitManager.GetReachableMovement
	local function trial(label, expected, change)
		reset()
		frames.activeRival = function(pid) return pid == PID end
		local id = 10354725
		local unit = { id = id, kind = "UNIT_APOSTLE", x = 32, y = 16, moves = 5, embarked = true }
		host.units[id] = unit
		for x = 29, 31 do
			host.barbarians[x] = { id = x, x = x, y = 16, kind = "UNIT_GALLEY", moves = 0 }
		end
		local origin, want, near, far = plotIndex(32,16), plotIndex(31,16), plotIndex(28,16), plotIndex(35,14)
		local land = { IsWater = function() return false end, IsCity = function() return false end,
			GetDistrictType = function() return -1 end }
		terrainPlots[origin] = { IsWater = function() return true end }
		terrainPlots[want], terrainPlots[near], terrainPlots[far] = terrainPlots[origin], land, land
		UnitManager.GetReachableMovement = function() return { near, far } end
		for _, tile in ipairs({want, near, far}) do
			host.paths[id .. ":" .. tile] = { plots = {origin, tile}, turns = {0, 1} }
		end
		local leg = row(id, "MOVE_TO", 31, 16)
		leg.frame = 1
		local rows = {leg}
		if change then change(unit,host.barbarians[29],rows,near,far) end
		board.holdVisibleBuilderCaptureLegs(PID, 189, rows)
		check("barbarian coast " .. label, leg.x .. "," .. leg.y, expected)
		check("barbarian coast error " .. label, lastEvent("agent_error"), nil)
	end
	trial("other shore", "28,16")
	trial("missionary", "28,16", function(u) u.kind = "UNIT_MISSIONARY" end)
	trial("passive", "28,16", function(u,g) g.abilities = {"ABILITY_TEST_PASSIVE"} end)
	trial("raider", "35,14", function(u,g) g.abilities = {"ABILITY_COASTAL_RAID"} end)
	trial("unknown", "35,14", function(u,g) g.ability_unknown = true end)
	trial("another vessel", "35,14", function(u,g) g.kind = "UNIT_CARAVEL" end)
	trial("fog", "35,14", function() host.hidden["28:16"] = true end)
	trial("land path", "35,14", function(u,g,rows,tile)
		host.paths[g.id .. ":" .. tile] = { plots = {plotIndex(29,16), tile}, turns = {0,1} }
	end)
	trial("too late", "35,14", function(u,g,rows,tile) host.paths[u.id .. ":" .. tile].turns[2] = 2 end)
	trial("other threat", "35,14", function()
		host.barbarians[51] = { id = 51, x = 28, y = 17, kind = "UNIT_WARRIOR", moves = 0 }
	end)
	trial("other landing", "35,14", function(u,g,rows)
		host.units[52] = {id = 52, x = 26, y = 15, kind = "UNIT_MISSIONARY", moves = 3}
		rows[2] = row(52, "MOVE_TO", 28, 16)
	end)
	trial("no prior escape", "31,16", function(u,g,rows,tile,far) host.paths[u.id .. ":" .. far] = nil end)
	frames.activeRival, UnitManager.GetReachableMovement = original, reachable
end

-- 1. A same-turn path is not capped.
reset()
host.units[10] = { id = 10, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.paths["10:" .. plotIndex(3, 1)] = { plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1) }, turns = { 0, 1, 1 } }
applyOrders(player, PID, 7, { row(10, "MOVE_TO", 3, 1) })
check("same-turn walk sent whole", ops(10), "UNITOPERATION_MOVE_TO@3,1")
check("nothing capped", board.stats.capped, 0)

-- 2. A two-turn path is sent as this turn's leg; the queue expects the capped plot.
reset()
host.units[11] = { id = 11, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.paths["11:" .. plotIndex(5, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1), plotIndex(4, 1), plotIndex(5, 1) },
	turns = { 0, 1, 1, 2, 2 } }
applyOrders(player, PID, 7, { row(11, "MOVE_TO", 5, 1), row(11, "FORTIFY") })
check("two-turn walk capped to its first leg", ops(11), "UNITOPERATION_MOVE_TO@3,1")
check("move_capped emitted with both plots", has(lastEvent("move_capped"), '"sent":[3,1]') and has(lastEvent("move_capped"), '"want":[5,1]'), true)
check("orders event counts the cap", has(lastEvent("orders"), '"move_capped":1'), true)
host.units[11].x, host.units[11].y = 3, 1   -- the host walked it to the capped plot
queue.drain(player, PID, 7)
check("queued fortify waits one settlement pass", ops(11), "UNITOPERATION_MOVE_TO@3,1")
queue.drain(player, PID, 7)
check("queued fortify fires after the CAPPED plot settles", ops(11), "UNITOPERATION_MOVE_TO@3,1;UNITOPERATION_FORTIFY@nil,nil")

-- 3. A path whose first step is next turn is refused by name.
reset()
host.units[12] = { id = 12, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 0 }
host.paths["12:" .. plotIndex(2, 1)] = { plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 2 } }
applyOrders(player, PID, 7, { row(12, "MOVE_TO", 2, 1) })
check("no-reach move issues nothing", ops(12), "")
check("refused as move_no_moves_this_turn", has(lastEvent("orders"), "move_no_moves_this_turn"), true)
check("orders event counts no_reach", has(lastEvent("orders"), '"move_no_reach":1'), true)

-- 4. A present one-entry path is the host's explicit no-route result. It must
-- be refused rather than sent, otherwise Civ VI accepts the request and spins
-- on its no-path sentinel forever.
reset()
host.units[26] = { id = 26, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.paths["26:" .. plotIndex(8, 8)] = {
	plots = { plotIndex(1, 1) }, turns = { 0 } }
applyOrders(player, PID, 7, { row(26, "MOVE_TO", 8, 8) })
check("one-entry no-route issues nothing", ops(26), "")
check("one-entry no-route is named", has(lastEvent("orders"), "move_no_path"), true)
check("one-entry no-route increments no_reach", has(lastEvent("orders"), '"move_no_reach":1'), true)

-- 5. A melee ATTACK is never capped, whatever the path says.
reset()
host.units[13] = { id = 13, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.paths["13:" .. plotIndex(4, 1)] = { plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1), plotIndex(4, 1) }, turns = { 0, 1, 2, 2 } }
applyOrders(player, PID, 7, { row(13, "ATTACK", 4, 1) })
check("attack sent uncapped", ops(13), "UNITOPERATION_MOVE_TO@4,1")

-- 5. The explicit opt-out keeps the ordinary per-row cap unchanged.
reset()
config.SettlerEscortCapSync = false
host.units[17] = { id = 17, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.units[18] = { id = 18, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.paths["17:" .. plotIndex(5, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1), plotIndex(4, 1), plotIndex(5, 1) },
	turns = { 0, 1, 1, 2, 2 } }
host.paths["17:" .. plotIndex(3, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1) }, turns = { 0, 1, 1 } }
host.paths["18:" .. plotIndex(5, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1), plotIndex(4, 1), plotIndex(5, 1) },
	turns = { 0, 1, 1, 1, 2 } }
host.paths["18:" .. plotIndex(3, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1) }, turns = { 0, 1, 1 } }
applyOrders(player, PID, 7, { row(17, "MOVE_TO", 5, 1), row(18, "MOVE_TO", 5, 1) })
check("opt-out: setter uses its cap", ops(17), "UNITOPERATION_MOVE_TO@3,1")
check("opt-out: guard keeps its own cap", ops(18), "UNITOPERATION_MOVE_TO@4,1")
check("opt-out: no escort sync event", lastEvent("escort_cap_synced"), nil)

-- 6. A matching explicit row is rewritten to the setter's actual leg.
reset()
config.SettlerEscortCapSync = true
host.units[17] = { id = 17, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.units[18] = { id = 18, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.paths["17:" .. plotIndex(5, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1), plotIndex(4, 1), plotIndex(5, 1) },
	turns = { 0, 1, 1, 2, 2 } }
host.paths["17:" .. plotIndex(3, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1) }, turns = { 0, 1, 1 } }
host.paths["18:" .. plotIndex(5, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1), plotIndex(4, 1), plotIndex(5, 1) },
	turns = { 0, 1, 1, 1, 2 } }
host.paths["18:" .. plotIndex(3, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1) }, turns = { 0, 1, 1 } }
local setterRow, guardRow = row(17, "MOVE_TO", 5, 1), row(18, "MOVE_TO", 5, 1)
applyOrders(player, PID, 7, { setterRow, guardRow })
check("matching: setter uses its cap", ops(17), "UNITOPERATION_MOVE_TO@3,1")
check("matching: guard follows setter cap", ops(18), "UNITOPERATION_MOVE_TO@3,1")
check("matching: guard row was rewritten", guardRow.x, 3)
check("matching: sync named both units", has(lastEvent("escort_cap_synced"), '"settler":17')
	and has(lastEvent("escort_cap_synced"), '"guard":18'), true)
check("matching: orders count the sync", has(lastEvent("orders"), '"escort_cap_synced":1'), true)

-- 7. The safe default supplies the row the planner omitted and applies it first.
reset()
host.units[19] = { id = 19, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.units[20] = { id = 20, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.paths["19:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
host.paths["20:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
local missingGuard = { row(19, "MOVE_TO", 2, 1) }
applyOrders(player, PID, 7, missingGuard)
check("shadow: guard moved before settler", ops(20), "UNITOPERATION_MOVE_TO@2,1")
check("shadow: setter still moved", ops(19), "UNITOPERATION_MOVE_TO@2,1")
check("shadow: row was inserted", #missingGuard, 2)
check("shadow: named both units", has(lastEvent("escort_shadow_injected"), '"settler":19')
	and has(lastEvent("escort_shadow_injected"), '"guard":20'), true)
check("shadow: not counted as CIVVIS order", has(lastEvent("orders"), '"seen":1')
	and has(lastEvent("orders"), '"applied":1'), true)
check("shadow: orders carry host outcome", has(lastEvent("orders"), '"escort_shadow_injected":1')
	and has(lastEvent("orders"), '"escort_shadow_applied":1')
	and has(lastEvent("orders"), '"escort_shadow_refused":0'), true)

-- 8. A guard that cannot reach the setter's leg retains its previous order.
reset()
config.SettlerEscortCapSync = true
host.units[17] = { id = 17, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.units[18] = { id = 18, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 0 }
host.paths["17:" .. plotIndex(5, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1), plotIndex(4, 1), plotIndex(5, 1) },
	turns = { 0, 1, 1, 2, 2 } }
host.paths["17:" .. plotIndex(3, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1) }, turns = { 0, 1, 1 } }
host.paths["18:" .. plotIndex(5, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1), plotIndex(4, 1), plotIndex(5, 1) },
	turns = { 0, 1, 1, 1, 2 } }
host.paths["18:" .. plotIndex(3, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1) }, turns = { 0, 2, 2 } }
applyOrders(player, PID, 7, { row(17, "MOVE_TO", 5, 1), row(18, "MOVE_TO", 5, 1) })
check("unreachable guard keeps its cap", ops(18), "UNITOPERATION_MOVE_TO@4,1")
check("unreachable guard is named", has(lastEvent("escort_cap_unresolved"), '"reason":"guard_still_capped"'), true)
check("orders count the unresolved guard", has(lastEvent("orders"), '"escort_cap_unresolved":1'), true)

-- 9. A missing but too-slow guard is not synthesized.
reset()
host.units[21] = { id = 21, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.units[22] = { id = 22, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 0 }
host.paths["21:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
host.paths["22:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 2 } }
applyOrders(player, PID, 7, { row(21, "MOVE_TO", 2, 1) })
check("too-slow missing guard does not move", ops(22), "")
check("too-slow missing guard is named", has(lastEvent("escort_cap_unresolved"), '"reason":"guard_still_capped"'), true)
check("too-slow missing guard is held, not injected", has(lastEvent("orders"), '"escort_shadow_injected":0')
	and has(lastEvent("orders"), '"escort_shadow_held":1'), true)

-- 10. Different original goals are not an escort contract.
reset()
config.SettlerEscortCapSync = true
host.units[17] = { id = 17, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.units[18] = { id = 18, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.paths["17:" .. plotIndex(5, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1), plotIndex(4, 1), plotIndex(5, 1) },
	turns = { 0, 1, 1, 2, 2 } }
host.paths["17:" .. plotIndex(3, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1) }, turns = { 0, 1, 1 } }
host.paths["18:" .. plotIndex(6, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1), plotIndex(4, 1), plotIndex(5, 1), plotIndex(6, 1) },
	turns = { 0, 1, 1, 1, 2, 2 } }
applyOrders(player, PID, 7, { row(17, "MOVE_TO", 5, 1), row(18, "MOVE_TO", 6, 1) })
check("different goal keeps guard route", ops(18), "UNITOPERATION_MOVE_TO@4,1")
check("different goal emits no sync", lastEvent("escort_cap_synced"), nil)

-- 11. A host-refused settler cannot pull its guard into a synthetic move.
reset()
host.units[23] = { id = 23, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.units[24] = { id = 24, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.paths["23:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
host.paths["24:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
host.blocked[23] = true
applyOrders(player, PID, 7, { row(23, "MOVE_TO", 2, 1) })
check("blocked setter has no shadow injection", lastEvent("escort_shadow_injected"), nil)
check("blocked setter does not synthesize a guard move", has(ops(24), "UNITOPERATION_MOVE_TO"), false)

-- 12. A rows-less opening watch must release after an asynchronous host walk
-- lands somewhere other than the requested coordinate.  The next brain frame
-- needs the actual landing, not an expectation that can never become true.
reset()
host.units[25] = { id = 25, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
queue.watch(25, { x = 5, y = 5 }, { x = 1, y = 1 })
host.units[25].x, host.units[25].y = 3, 2
queue.drain(player, PID, 7)
check("mismatched async landing releases its watch", queue.pendingCount(), 0)

-- 13. Queued paths: combat units cancelled, civilians kept, count reported.
reset()
host.units[14] = { id = 14, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.units[15] = { id = 15, kind = "UNIT_SETTLER", x = 2, y = 2, moves = 2 }
host.units[16] = { id = 16, kind = "UNIT_ARCHER", x = 3, y = 3, moves = 2 }
host.queued[14] = plotIndex(9, 9)
host.queued[15] = plotIndex(8, 8)
board.cancelQueuedPaths(player, PID, 7)
check("one combat unit cancelled", #host.cmds, 1)
check("it was the warrior, not the settler", host.cmds[1] and host.cmds[1].id, 14)
check("cancel used UNITCOMMAND_CANCEL", host.cmds[1] and host.cmds[1].cmd, "UNITCOMMAND_CANCEL")
check("queued_paths reported", has(lastEvent("queued_paths"), '"found":2') and has(lastEvent("queued_paths"), '"cancelled":1'), true)

-- 14. The direct live-loss geometry is held: a new settler leaving a city for
-- a tile within a barbarian scout's measured two-plot reach cannot spend its
-- opening turn there without a guard.
reset()
host.cities[1] = { x = 1, y = 1 }
host.units[30] = { id = 30, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.barbarians[90] = { id = 90, kind = "UNIT_SCOUT", x = 2, y = 3, moves = 0 }
host.paths["30:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(30, "MOVE_TO", 1, 2) })
check("visible scout: setter stays in city", ops(30), "")
check("visible scout: hold names setter and scout", has(lastEvent("settler_scout_capture_hold"), '"settler":30')
	and has(lastEvent("settler_scout_capture_hold"), '"scout":90'), true)
check("visible scout: order is an explicit held refusal", has(lastEvent("orders"), "settler_scout_capture_hold"), true)
check("visible scout: orders count the held capture leg", has(lastEvent("orders"), '"settler_scout_capture_held":1'), true)

-- A refusal is not enough when the Settler already stands inside the scout's
-- measured envelope.  The host can prove a one-step retreat, so rewrite the
-- actuation leg to that safe tile instead of leaving the civilian exposed.
reset()
host.units[32] = { id = 32, kind = "UNIT_SETTLER", x = 1, y = 2, moves = 2 }
host.barbarians[92] = { id = 92, kind = "UNIT_SCOUT", x = 1, y = 4, moves = 0 }
host.paths["32:" .. plotIndex(1, 3)] = {
	plots = { plotIndex(1, 2), plotIndex(1, 3) }, turns = { 0, 1 } }
host.paths["32:" .. plotIndex(1, 1)] = {
	plots = { plotIndex(1, 2), plotIndex(1, 1) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(32, "MOVE_TO", 1, 3) })
check("exposed scout leg retreats to a safe neighbour", ops(32), "UNITOPERATION_MOVE_TO@1,1")
check("exposed scout retreat records the original target", has(lastEvent("settler_capture_escape"), '"want":[1,3]')
	and has(lastEvent("settler_capture_escape"), '"sent":[1,1]'), true)
check("exposed scout retreat is not counted as a hold", has(lastEvent("orders"), '"settler_scout_capture_held":0'), true)

-- The safety decision is made against the first host leg, not the far-away
-- planner target.  This catches a queued route whose current cap ends beside
-- the scout even though its intended city site is two turns away.
reset()
host.cities[1] = { x = 1, y = 1 }
host.units[36] = { id = 36, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.barbarians[96] = { id = 96, kind = "UNIT_SCOUT", x = 2, y = 3, moves = 0 }
host.paths["36:" .. plotIndex(1, 4)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2), plotIndex(1, 3), plotIndex(1, 4) },
	turns = { 0, 1, 1, 2 } }
host.paths["36:" .. plotIndex(1, 3)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2), plotIndex(1, 3) }, turns = { 0, 1, 1 } }
applyOrders(player, PID, 7, { row(36, "MOVE_TO", 1, 4) })
check("capped scout leg: setter stays in city", ops(36), "")
check("capped scout leg: event distinguishes want from sent", has(lastEvent("settler_scout_capture_hold"), '"want":[1,4]')
	and has(lastEvent("settler_scout_capture_hold"), '"sent":[1,3]'), true)

-- The scout floor protects the travelling leg as well as a first city
-- departure.  A lone settler must not enter the measured two-plot capture
-- geometry merely because it began this turn outside a city.
reset()
host.units[31] = { id = 31, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.barbarians[91] = { id = 91, kind = "UNIT_SCOUT", x = 3, y = 4, moves = 0 }
host.paths["31:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(31, "MOVE_TO", 1, 2) })
check("travelling setter stays out of two-step scout capture leg", ops(31), "")
check("travelling setter hold names the scout", has(lastEvent("settler_scout_capture_hold"), '"settler":31')
	and has(lastEvent("settler_scout_capture_hold"), '"scout":91'), true)

-- A scout hold protects the current tile too.  The live loss at turn 47 of
-- civvis-20260827T183146Z held the Settler's unsafe leg but let a warrior
-- sharing its current tile take an unrelated route; the scout then captured
-- the now-lone Settler.  Keep that guard put while the scout covers both
-- the rejected leg and the tile the Settler must remain on.
reset()
host.units[42] = { id = 42, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.units[43] = { id = 43, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.barbarians[100] = { id = 100, kind = "UNIT_SCOUT", x = 3, y = 3, moves = 0 }
host.paths["42:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
host.paths["43:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(42, "MOVE_TO", 2, 1), row(43, "MOVE_TO", 1, 2) })
check("scout-held setter stays put", ops(42), "")
check("scout-held co-located guard does not leave", ops(43), "")
check("scout-held guard is held off fallback", board.escortHolds[43], true)
check("scout-held guard event identifies both units", has(lastEvent("settler_scout_guard_hold"), '"settler":42')
	and has(lastEvent("settler_scout_guard_hold"), '"guard":43'), true)

-- A scout that covers only the rejected destination leaves a co-located guard
-- mobile: the Settler is safe on its current tile, so retaining the guard
-- would turn an actuation floor into needless army paralysis.
reset()
host.units[44] = { id = 44, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.units[45] = { id = 45, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.barbarians[101] = { id = 101, kind = "UNIT_SCOUT", x = 1, y = 4, moves = 0 }
host.paths["44:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
host.paths["45:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(44, "MOVE_TO", 1, 2), row(45, "MOVE_TO", 2, 1) })
check("destination-only scout still holds setter", ops(44), "")
check("destination-only scout leaves guard mobile", ops(45), "UNITOPERATION_MOVE_TO@2,1")
check("destination-only scout emits no guard hold", lastEvent("settler_scout_guard_hold"), nil)

-- The narrowed radius preserves a normal travel leg once the known scout is
-- outside the measured two-step capture reach.
reset()
host.units[41] = { id = 41, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.barbarians[99] = { id = 99, kind = "UNIT_SCOUT", x = 4, y = 5, moves = 0 }
host.paths["41:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(41, "MOVE_TO", 1, 2) })
check("distant scout leaves travelling setter mobile", ops(41), "UNITOPERATION_MOVE_TO@1,2")

reset()
host.cities[1] = { x = 1, y = 1 }
host.units[32] = { id = 32, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.barbarians[92] = { id = 92, kind = "UNIT_SCOUT", x = 2, y = 3, moves = 0 }
host.hidden["2:3"] = true
host.paths["32:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(32, "MOVE_TO", 1, 2) })
check("invisible scout: setter still moves", ops(32), "UNITOPERATION_MOVE_TO@1,2")

-- The movement fallback consults the same sight as the Settler hold.
-- An enemy on visible ground still requires individual detection.
reset()
host.units[32] = { id = 32, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.barbarians[92] = { id = 92, kind = "UNIT_SCOUT", x = 2, y = 3, moves = 0 }
host.barbarians[93] = { id = 93, kind = "UNIT_WARRIOR", x = 5, y = 3, moves = 2 }
host.hidden["5:3"] = true
host.undetected = 92
host.paths["32:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(32, "MOVE_TO", 1, 2) })
check("undetected scout leaves the Settler mobile", ops(32), "UNITOPERATION_MOVE_TO@1,2")
check("hidden warrior does not steer a fallback", board.hostilePlots(PID)["5,3"], nil)
host.hidden["5:3"], host.undetected = nil, 93
check("undetected warrior on visible ground does not steer a fallback", board.hostilePlots(PID)["5,3"], nil)
host.undetected = nil
check("detected warrior steers a fallback", board.hostilePlots(PID)["5,3"], true)

-- The turn-18 shelter plan in civvis-20260928T032649Z was internally sound:
-- the three-move Settler had a one-point step onto an adjacent chosen city
-- site and an exact FOUND_CITY follow-up.  The generic raider hold vetoed the
-- step, so founding never ran and the Settler remained beside the raiders
-- until its guard died.  Let that narrow host-proven hand-off complete: the
-- failed off-site found is queued behind the walk and fires after arrival.
reset()
host.units[58] = { id = 58, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 3 }
host.barbarians[106] = { id = 106, kind = "UNIT_SCOUT", x = 1, y = 3, moves = 0 }
host.barbarians[107] = { id = 107, kind = "UNIT_HORSEMAN", x = 2, y = 3, moves = 0 }
host.paths["58:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 }, obstacles = {} }
movementCosts[plotIndex(1, 2)] = 1
applyOrders(player, PID, 7, { row(58, "MOVE_TO", 1, 2), row(58, "FOUND_CITY", 1, 2) })
check("founding shelter: exposed one-step walk is sent", ops(58), "UNITOPERATION_MOVE_TO@1,2")
check("founding shelter: scout hold is bypassed", lastEvent("settler_scout_capture_hold"), nil)
check("founding shelter: combat hold is bypassed",
	lastEvent("settler_barbarian_combat_capture_hold"), nil)
check("founding shelter: exact reserve is recorded",
	has(lastEvent("settler_founding_shelter_allowed"), '"moves":3')
	and has(lastEvent("settler_founding_shelter_allowed"), '"movement_cost":1'), true)
check("founding shelter: orders count the hand-off",
	has(lastEvent("orders"), '"settler_founding_shelter_allowed":1'), true)
host.arrive(58)
check("founding shelter: arrival retains founding movement", host.units[58].moves, 2)
queue.drain(player, PID, 7)
queue.drain(player, PID, 7)
check("founding shelter: queued found fires on arrival", ops(58),
	"UNITOPERATION_MOVE_TO@1,2;UNITOPERATION_FOUND_CITY@nil,nil")

-- A matching intent is not enough without movement left after the step.  The
-- ordinary capture floor remains in force when arrival would exhaust the unit.
reset()
host.units[58] = { id = 58, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 1 }
host.barbarians[106] = { id = 106, kind = "UNIT_SCOUT", x = 1, y = 3, moves = 0 }
host.paths["58:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 }, obstacles = {} }
movementCosts[plotIndex(1, 2)] = 1
applyOrders(player, PID, 7, { row(58, "MOVE_TO", 1, 2), row(58, "FOUND_CITY", 1, 2) })
check("founding shelter: exhausted arrival stays held", ops(58), "")
check("founding shelter: exhausted arrival emits no allowance",
	lastEvent("settler_founding_shelter_allowed"), nil)

-- Crossing a river can consume the remaining allowance independently of the
-- destination's terrain cost.  WorldInput exposes that crossing in the native
-- path's obstacles list, so the bridge must keep the conservative hold.
reset()
host.units[58] = { id = 58, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 3 }
host.barbarians[106] = { id = 106, kind = "UNIT_SCOUT", x = 1, y = 3, moves = 0 }
host.paths["58:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 },
	obstacles = { plotIndex(1, 1) } }
movementCosts[plotIndex(1, 2)] = 1
applyOrders(player, PID, 7, { row(58, "MOVE_TO", 1, 2), row(58, "FOUND_CITY", 1, 2) })
check("founding shelter: river arrival stays held", ops(58), "")
check("founding shelter: river arrival emits no allowance",
	lastEvent("settler_founding_shelter_allowed"), nil)

-- The founding row must name the exact same site.  A nearby or stale found
-- target cannot turn an otherwise exposed travel leg into a shelter hand-off.
reset()
host.units[58] = { id = 58, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 3 }
host.barbarians[106] = { id = 106, kind = "UNIT_SCOUT", x = 1, y = 3, moves = 0 }
host.paths["58:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 }, obstacles = {} }
movementCosts[plotIndex(1, 2)] = 1
applyOrders(player, PID, 7, { row(58, "MOVE_TO", 1, 2), row(58, "FOUND_CITY", 2, 2) })
check("founding shelter: mismatched site stays held", ops(58), "")
check("founding shelter: mismatched site emits no allowance",
	lastEvent("settler_founding_shelter_allowed"), nil)

-- The live loss geometry: a visible non-scout combat unit beside the actual
-- leg holds both a travelling settler and the explicit escort that the host
-- synchronized to it.  This is intentionally not limited to a city origin.
reset()
host.units[33] = { id = 33, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.units[34] = { id = 34, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.barbarians[93] = { id = 93, kind = "UNIT_MAN_AT_ARMS", x = 2, y = 3, moves = 2 }
host.paths["33:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
host.paths["34:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(33, "MOVE_TO", 1, 2), row(34, "MOVE_TO", 1, 2) })
check("visible combat: setter stays out of capture leg", ops(33), "")
check("visible combat: synced guard stays with setter", ops(34), "")
check("visible combat: hold names hostile and exact setter", has(lastEvent("settler_barbarian_combat_capture_hold"), '"settler":33')
	and has(lastEvent("settler_barbarian_combat_capture_hold"), '"hostile":93'), true)
check("visible combat: order reports combat hold", has(lastEvent("orders"), '"settler_barbarian_combat_capture_held":1'), true)
check("visible combat: guard is held off automation", board.escortHolds[34], true)

-- The same safety applies when the host had to synthesize the matching guard
-- row.  Refusing the settler must not send that host-only escort ahead alone.
reset()
host.units[37] = { id = 37, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.units[38] = { id = 38, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.barbarians[97] = { id = 97, kind = "UNIT_MUSKETMAN", x = 2, y = 3, moves = 2 }
host.paths["37:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
host.paths["38:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(37, "MOVE_TO", 1, 2) })
check("visible combat shadow: setter stays out of capture leg", ops(37), "")
check("visible combat shadow: synthetic guard stays with setter", ops(38), "")
check("visible combat shadow: host row was held, not applied", has(lastEvent("orders"), '"escort_shadow_injected":1')
	and has(lastEvent("orders"), '"escort_shadow_refused":1'), true)

-- A nearby guard with no existing order is rescued onto the settler's current
-- tile when the settler's move is held.  This is the live t73 geometry: the
-- warrior is adjacent rather than co-located, so refusing the settler alone
-- would leave it capturable before the next export.
reset()
host.units[47] = { id = 47, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.units[48] = { id = 48, kind = "UNIT_WARRIOR", x = 2, y = 1, moves = 2 }
host.barbarians[95] = { id = 95, kind = "UNIT_MAN_AT_ARMS", x = 2, y = 2, moves = 2 }
host.paths["47:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
host.paths["48:" .. plotIndex(1, 1)] = {
	plots = { plotIndex(2, 1), plotIndex(1, 1) }, turns = { 0, 1 } }
local rescueRows = { row(47, "MOVE_TO", 1, 2) }
applyOrders(player, PID, 7, rescueRows)
check("visible combat rescue: setter stays out of capture leg", ops(47), "")
check("visible combat rescue: nearby guard joins current tile", ops(48), "UNITOPERATION_MOVE_TO@1,1")
check("visible combat rescue: row is inserted before held setter", rescueRows[1].subject, 48)
check("visible combat rescue: event names both units", has(lastEvent("settler_barbarian_combat_guard_rescue"), '"settler":47')
	and has(lastEvent("settler_barbarian_combat_guard_rescue"), '"guard":48'), true)
check("visible combat rescue: shadow is applied, not counted as CIVVIS work",
	has(lastEvent("orders"), '"settler_barbarian_combat_guard_rescued":1')
	and has(lastEvent("orders"), '"escort_shadow_applied":1'), true)

-- 21. The guard is weighed against every barbarian in reach.  Run
-- civvis-20261224T195337Z held a Settler and its Eagle Warrior, in full health,
-- on five turns from 36 to 44 for Warriors and an Archer it would have outlasted.
REAL_STRENGTH = {
	UNIT_WARRIOR = { 20, 0, 0, 2 }, UNIT_AZTEC_EAGLE_WARRIOR = { 28, 0, 0, 2 },
	UNIT_ARCHER = { 15, 25, 2, 2 }, UNIT_SCOUT = { 10, 0, 0, 3 },
	UNIT_MAN_AT_ARMS = { 45, 0, 0, 2 }, UNIT_MUSKETMAN = { 55, 0, 0, 2 },
}
local function dry(x, y)
	terrainPlots[plotIndex(x, y)] = {
		IsWater = function() return false end, IsCity = function() return false end,
		GetDistrictType = function() return -1 end, GetFeatureType = function() return -1 end,
		GetX = function() return x end, GetY = function() return y end,
	}
end
for _, case in ipairs({
	-- 37.5 against 100 health: one Warrior cannot kill another in a turn.
	{ name = "one Warrior", raiders = { "UNIT_WARRIOR" }, goes = true, worst = 38 },
	{ name = "two Warriors", raiders = { "UNIT_WARRIOR", "UNIT_WARRIOR" }, goes = true, worst = 75 },
	{ name = "three Warriors", raiders = { "UNIT_WARRIOR", "UNIT_WARRIOR", "UNIT_WARRIOR" } },
	{ name = "three Warriors, an Eagle Warrior", guard = "UNIT_AZTEC_EAGLE_WARRIOR",
		raiders = { "UNIT_WARRIOR", "UNIT_WARRIOR", "UNIT_WARRIOR" }, goes = false },
	{ name = "two Warriors, an Eagle Warrior", guard = "UNIT_AZTEC_EAGLE_WARRIOR",
		raiders = { "UNIT_WARRIOR", "UNIT_WARRIOR" }, goes = true, worst = 55 },
	{ name = "an Archer shoots with its ranged strength", raiders = { "UNIT_ARCHER" }, goes = true, worst = 46 },
	-- A scout raises no hold, but its blow counts beside the others'.
	{ name = "two Warriors and a Scout", raiders = { "UNIT_WARRIOR", "UNIT_WARRIOR", "UNIT_SCOUT" } },
	-- The two hostiles of civvis-20260827T081925Z.
	{ name = "a Man-at-Arms", raiders = { "UNIT_MAN_AT_ARMS" } },
	{ name = "a Musketman", raiders = { "UNIT_MUSKETMAN" } },
	{ name = "a wounded guard", raiders = { "UNIT_WARRIOR" }, damage = 50 },
	{ name = "unknown health", raiders = { "UNIT_WARRIOR" }, unknown = true },
	{ name = "onto water", raiders = { "UNIT_WARRIOR" }, wet = true },
	{ name = "a guard ordered elsewhere", raiders = { "UNIT_WARRIOR" }, elsewhere = true },
	{ name = "no guard", raiders = { "UNIT_WARRIOR" }, alone = true },
	{ name = "switched off", raiders = { "UNIT_WARRIOR" }, off = true },
}) do
	reset()
	if not case.wet then dry(1, 2) end
	if case.off then config.GuardedSettlerLegs = false end
	host.units[80] = { id = 80, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
	if not case.alone then
		host.units[81] = { id = 81, kind = case.guard or "UNIT_WARRIOR", x = 1, y = 1, moves = 2,
			damage = case.damage, max_damage = not case.unknown and 100 or nil }
	end
	for i, kind in ipairs(case.raiders) do
		host.barbarians[120 + i] = { id = 120 + i, kind = kind, x = i, y = 4, moves = 0, max_damage = 100 }
	end
	for _, id in ipairs({ 80, 81 }) do
		host.paths[id .. ":" .. plotIndex(1, 2)] = {
			plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
	end
	host.paths["81:" .. plotIndex(2, 1)] = {
		plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
	local rows = { row(80, "MOVE_TO", 1, 2) }
	if not case.alone then
		rows[2] = row(81, "MOVE_TO", case.elsewhere and 2 or 1, case.elsewhere and 1 or 2)
	end
	applyOrders(player, PID, 7, rows)
	local onward = case.goes and "UNITOPERATION_MOVE_TO@1,2" or ""
	check("guard weighed, " .. case.name .. ": Settler", ops(80), onward)
	if not case.alone and not case.elsewhere then
		check("guard weighed, " .. case.name .. ": guard", ops(81), onward)
	end
	check("guard weighed, " .. case.name .. ": counted", has(lastEvent("orders"),
		'"settler_guarded_leg_allowed":' .. (case.goes and 1 or 0)), true)
	check("guard weighed, " .. case.name .. ": worst blow named",
		has(lastEvent("settler_guarded_leg_allowed"), '"worst_damage":' .. tostring(case.worst)), case.goes == true)
end
config.GuardedSettlerLegs = nil
REAL_STRENGTH = {}

-- When no guard is available, an exposed Settler still gets a proven retreat
-- rather than waiting on the combat threat's current tile.  This mirrors the
-- live turn-20 loss where the held destination was safe by the mirror but the
-- stationary Settler was already inside the host's BaseMoves envelope.
reset()
host.units[53] = { id = 53, kind = "UNIT_SETTLER", x = 1, y = 2, moves = 2 }
host.barbarians[104] = { id = 104, kind = "UNIT_WARRIOR", x = 1, y = 4, moves = 0 }
host.paths["53:" .. plotIndex(1, 3)] = {
	plots = { plotIndex(1, 2), plotIndex(1, 3) }, turns = { 0, 1 } }
host.paths["53:" .. plotIndex(1, 1)] = {
	plots = { plotIndex(1, 2), plotIndex(1, 1) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(53, "MOVE_TO", 1, 3) })
check("exposed combat leg retreats without a guard", ops(53), "UNITOPERATION_MOVE_TO@1,1")
check("exposed combat retreat identifies the threat", has(lastEvent("settler_capture_escape"), '"settler":53')
	and has(lastEvent("settler_capture_escape"), '"sent":[1,1]'), true)
check("exposed combat retreat is not counted as a hold", has(lastEvent("orders"), '"settler_barbarian_combat_capture_held":0'), true)

-- If every adjacent escape is covered, refusing the planned leg still leaves
-- the Settler on a capturable tile.  A normal Settler has two movement points;
-- ask the host for a safe two-hex route before giving up and holding it.
reset()
host.units[56] = { id = 56, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.barbarians[104] = { id = 104, kind = "UNIT_HORSEMAN", x = 1, y = 4, moves = 0 }
host.paths["56:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
host.paths["56:" .. plotIndex(3, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1) }, turns = { 0, 1, 1 } }
-- Make the threat's current and adjacent answers explicit.  The deeper
-- destination has no path answer and is outside the conservative two-hex
-- BaseMoves fallback, which isolates the two-ring escape search.
for _, p in ipairs({ { 1, 1 }, { 0, 1 }, { 2, 1 }, { 1, 0 }, { 2, 0 }, { 0, 2 }, { 1, 2 } }) do
	host.paths["104:" .. plotIndex(p[1], p[2])] = {
		plots = { plotIndex(1, 4), plotIndex(p[1], p[2]) }, turns = { 0, 1 } }
end
applyOrders(player, PID, 7, { row(56, "MOVE_TO", 2, 1) })
check("two-ring combat retreat reaches a safe destination", ops(56), "UNITOPERATION_MOVE_TO@3,1")
check("two-ring combat retreat identifies the escape", has(lastEvent("settler_capture_escape"), '"settler":56')
	and has(lastEvent("settler_capture_escape"), '"sent":[3,1]'), true)
check("two-ring combat retreat is not counted as a hold", has(lastEvent("orders"), '"settler_barbarian_combat_capture_held":0'), true)

-- No tile out of reach is not a reason to hold where the threat already
-- stands adjacent.  Live run 20261213T005314Z t41: a Warrior at distance 1,
-- the brain's retreat two tiles away refused because the Warrior's BaseMoves
-- reached it, the Settler held at distance 1 and was captured.  The reachable
-- tile farther from the only threat is taken instead.
reset()
host.units[61] = { id = 61, kind = "UNIT_SETTLER", x = 1, y = 2, moves = 2 }
host.barbarians[105] = { id = 105, kind = "UNIT_WARRIOR", x = 1, y = 3, moves = 0 }
host.paths["61:" .. plotIndex(1, 1)] = {
	plots = { plotIndex(1, 2), plotIndex(1, 1) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(61, "MOVE_TO", 1, 1) })
check("adjacent threat: the farther reachable leg is sent", ops(61), "UNITOPERATION_MOVE_TO@1,1")
check("adjacent threat: the escape is marked lesser",
	has(lastEvent("settler_capture_escape"), '"lesser":true')
	and has(lastEvent("settler_capture_escape"), '"sent":[1,1]')
	and has(lastEvent("settler_capture_escape"), '"nearest":2')
	and has(lastEvent("settler_capture_escape"), '"from_nearest":1'), true)
check("adjacent threat: counted as lesser exposure, not a hold",
	has(lastEvent("orders"), '"settler_capture_lesser_exposure":1')
	and has(lastEvent("orders"), '"settler_barbarian_combat_capture_held":0'), true)

-- A tile no less exposed than the Settler's own is no escape: the hold stands.
reset()
host.units[62] = { id = 62, kind = "UNIT_SETTLER", x = 1, y = 2, moves = 2 }
host.barbarians[106] = { id = 106, kind = "UNIT_WARRIOR", x = 1, y = 3, moves = 0 }
host.paths["62:" .. plotIndex(2, 2)] = {
	plots = { plotIndex(1, 2), plotIndex(2, 2) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(62, "MOVE_TO", 2, 2) })
check("equal exposure: the leg is still held", ops(62), "")
check("equal exposure: counted as a hold, not lesser",
	has(lastEvent("orders"), '"settler_barbarian_combat_capture_held":1')
	and has(lastEvent("orders"), '"settler_capture_lesser_exposure":0'), true)

-- A combat unit on the Settler's tile may be what keeps it.  The live t41
-- Settler stood with a 35-hp Warrior the brain had priced as outmatched, and
-- the brain's own leg was the retreat: that leg is taken.
reset()
host.units[65] = { id = 65, kind = "UNIT_SETTLER", x = 1, y = 2, moves = 2 }
host.units[66] = { id = 66, kind = "UNIT_WARRIOR", x = 1, y = 2, moves = 2 }
host.barbarians[107] = { id = 107, kind = "UNIT_WARRIOR", x = 1, y = 3, moves = 0 }
host.paths["65:" .. plotIndex(1, 1)] = {
	plots = { plotIndex(1, 2), plotIndex(1, 1) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(65, "MOVE_TO", 1, 1) })
check("stacked guard: the brain's retreat leg is sent", ops(65), "UNITOPERATION_MOVE_TO@1,1")
check("stacked guard: the retreat is a lesser escape",
	has(lastEvent("settler_capture_escape"), '"lesser":true'), true)

-- With the guard on its tile and a planner leg that does not retreat, the
-- Settler is not taken from its guard for a lone tile: the hold stands.
reset()
host.units[67] = { id = 67, kind = "UNIT_SETTLER", x = 1, y = 2, moves = 2 }
host.units[68] = { id = 68, kind = "UNIT_WARRIOR", x = 1, y = 2, moves = 2 }
host.barbarians[108] = { id = 108, kind = "UNIT_WARRIOR", x = 1, y = 3, moves = 0 }
host.paths["67:" .. plotIndex(2, 2)] = {
	plots = { plotIndex(1, 2), plotIndex(2, 2) }, turns = { 0, 1 } }
host.paths["67:" .. plotIndex(1, 1)] = {
	plots = { plotIndex(1, 2), plotIndex(1, 1) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(67, "MOVE_TO", 2, 2) })
check("stacked guard, onward leg: the Settler holds with its guard", ops(67), "")
check("stacked guard, onward leg: no lesser escape",
	has(lastEvent("orders"), '"settler_capture_lesser_exposure":0')
	and has(lastEvent("orders"), '"settler_barbarian_combat_capture_held":1'), true)

-- Ranking: fewer threats reaching first, then the nearest threat farthest.
-- Origin (5,5): T1 at (5,4) adjacent and T2 at (7,5) two away both reach it.
-- (4,5): only T1 reaches, at 1.  (6,5): both reach, nearest 1 -- no better.
-- (5,6): both reach, nearest 2 -- better than the origin, but behind (4,5).
reset()
UnitManager.GetReachableMovement = nil
host.units[64] = { id = 64, kind = "UNIT_SETTLER", x = 5, y = 5, moves = 2 }
for _, p in ipairs({ { 4, 5 }, { 6, 5 }, { 5, 6 } }) do
	host.paths["64:" .. plotIndex(p[1], p[2])] = {
		plots = { plotIndex(5, 5), plotIndex(p[1], p[2]) }, turns = { 0, 1 } }
end
local lesserEscape
local lesserThreats = { { x = 5, y = 4 }, { x = 7, y = 5 } }
local function withinTwo(threat, x, y)
	return Map.GetPlotDistance(x, y, threat.x, threat.y) <= 2
end
lesserEscape = CivvisBoard.findSettlerCaptureEscape(unitObject(host.units[64]), 5, 5, 6, 5,
	lesserThreats, withinTwo, PID)
check("lesser is opt-in: without it no exposed tile is an escape", lesserEscape, nil)
lesserEscape = CivvisBoard.findSettlerCaptureEscape(unitObject(host.units[64]), 5, 5, 6, 5,
	lesserThreats, withinTwo, PID, true)
check("lesser ranks fewer reaching threats first", lesserEscape and (lesserEscape.x .. "," .. lesserEscape.y), "4,5")
check("lesser reports both exposures", lesserEscape and (lesserEscape.reaching .. "/" .. lesserEscape.fromReaching), "1/2")
host.paths["64:" .. plotIndex(4, 5)] = nil
lesserEscape = CivvisBoard.findSettlerCaptureEscape(unitObject(host.units[64]), 5, 5, 6, 5,
	lesserThreats, withinTwo, PID, true)
check("lesser then takes the same count from farther", lesserEscape and (lesserEscape.x .. "," .. lesserEscape.y), "5,6")
host.paths["64:" .. plotIndex(5, 6)] = nil
lesserEscape = CivvisBoard.findSettlerCaptureEscape(unitObject(host.units[64]), 5, 5, 6, 5,
	lesserThreats, withinTwo, PID, true)
check("lesser never takes a tile no better than the origin", lesserEscape, nil)
host.paths["64:" .. plotIndex(8, 8)] = {
	plots = { plotIndex(5, 5), plotIndex(8, 8) }, turns = { 0, 1 } }
UnitManager.GetReachableMovement = function() return { plotIndex(8, 8) } end
lesserEscape = CivvisBoard.findSettlerCaptureEscape(unitObject(host.units[64]), 5, 5, 6, 5,
	lesserThreats, withinTwo, PID, true)
check("a fully safe tile still wins over every lesser one",
	lesserEscape and (lesserEscape.x .. "," .. lesserEscape.y .. ":" .. tostring(lesserEscape.lesser)), "8,8:nil")
UnitManager.GetReachableMovement = nil

-- Gran Colombia and roads can expose escapes beyond the fallback's two rings.
-- Host movement candidates still need a same-turn path and threat clearance.
reset()
host.units[57] = { id = 57, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 3 }
host.paths["57:" .. plotIndex(4, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1), plotIndex(3, 1), plotIndex(4, 1) },
	turns = { 0, 1, 1, 1 } }
UnitManager.GetReachableMovement = function() return { plotIndex(4, 1), plotIndex(4, 1) } end
local escape = CivvisBoard.findSettlerCaptureEscape(unitObject(host.units[57]), 1, 1, 4, 1,
	{ {} }, function(_, x) return x < 4 end)
check("host movement admits a safe third-ring escape", escape and escape.x, 4)
host.barbarians[104] = { id = 104, kind = "UNIT_HORSEMAN", x = 1, y = 4, moves = 0 }
host.paths["57:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
for _, p in ipairs({ { 1, 1 }, { 2, 1 } }) do
	host.paths["104:" .. plotIndex(p[1], p[2])] = {
		plots = { plotIndex(1, 4), plotIndex(p[1], p[2]) }, turns = { 0, 1 } }
end
applyOrders(player, PID, 7, { row(57, "MOVE_TO", 2, 1) })
check("third-ring escape reaches native order emission", ops(57), "UNITOPERATION_MOVE_TO@4,1")
check("third-ring escape records its destination",
	has(lastEvent("settler_capture_escape"), '"sent":[4,1]'), true)
host.paths["57:" .. plotIndex(4, 1)].turns = { 0, 1, 1, 2 }
escape = CivvisBoard.findSettlerCaptureEscape(unitObject(host.units[57]), 1, 1, 4, 1,
	{ {} }, function(_, x) return x < 4 end)
check("host movement cannot override a next-turn path", escape, nil)
host.paths["57:" .. plotIndex(4, 1)].turns = { 0, 1, 1, 1 }
escape = CivvisBoard.findSettlerCaptureEscape(unitObject(host.units[57]), 1, 1, 4, 1,
	{ {} }, function() return true end)
check("host movement cannot override a threat", escape, nil)
host.paths["57:" .. plotIndex(7, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(4, 1), plotIndex(7, 1) }, turns = { 0, 1, 1 } }
UnitManager.GetReachableMovement = function() return { plotIndex(7, 1) } end
escape = CivvisBoard.findSettlerCaptureEscape(unitObject(host.units[57]), 1, 1, 7, 1,
	{ {} }, function(_, x) return x < 7 end)
check("host road reach is not guessed from movement points", escape and escape.x, 7)
UnitManager.GetReachableMovement = function() error("unavailable") end
escape = CivvisBoard.findSettlerCaptureEscape(unitObject(host.units[57]), 1, 1, 2, 1,
	{}, function() return false end)
check("unavailable movement API preserves the local fallback", escape and escape.x, 2)
UnitManager.GetReachableMovement = nil

-- 20. Our own city is shelter.  Live run 20261212T040643Z: the brain sent a
-- Settler into Bergen, one tile away, at t50 and t54; a Swordsman two tiles
-- from the city made the BaseMoves fallback read the city as a capture tile,
-- both legs were refused, and the Settler was captured beside the city.
-- Our cities are the player's city list; `cityPlot` builds a plot that reads
-- as a city to the host, with a city centre whose garrison has taken
-- `damage` of 200 (the rival's city must not count however healthy it is).
local function cityPlot(owner, damage)
	return {
		IsCity = function() return true end,
		GetOwner = function() return owner end,
		IsWater = function() return false end,
		GetDistrictType = function() return 0 end,
		GetFeatureType = function() return -1 end,
		district = {
			GetDefenseStrength = function() return 28 end,
			GetDamage = function() return damage or 0 end,
			GetMaxDamage = function() return 200 end,
		},
	}
end
local savedCityManager = rawget(_G, "CityManager")
CityManager = { GetDistrictAt = function(plot) return plot and plot.district end }
local function ourCity(x, y, damage)
	host.cities[1] = { x = x, y = y }
	terrainPlots[plotIndex(x, y)] = cityPlot(PID, damage)
end
reset()
ourCity(2, 1)
host.units[60] = { id = 60, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.barbarians[110] = { id = 110, kind = "UNIT_SWORDSMAN", x = 4, y = 1, moves = 0 }
host.paths["60:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(60, "MOVE_TO", 2, 1) })
check("own city shelter: a leg into our city is not held", ops(60), "UNITOPERATION_MOVE_TO@2,1")
check("own city shelter: no capture hold is counted",
	has(lastEvent("orders"), '"settler_barbarian_combat_capture_held":0'), true)

reset()
terrainPlots[plotIndex(2, 1)] = cityPlot(5)
host.units[60] = { id = 60, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.barbarians[110] = { id = 110, kind = "UNIT_SWORDSMAN", x = 4, y = 1, moves = 0 }
host.paths["60:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(60, "MOVE_TO", 2, 1) })
check("rival city is not shelter: the leg is held", ops(60), "")

-- A city at half health or less may fall in the raiders' turn: not shelter.
reset()
ourCity(2, 1, 120)
host.units[60] = { id = 60, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.barbarians[110] = { id = 110, kind = "UNIT_SWORDSMAN", x = 4, y = 1, moves = 0 }
host.paths["60:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(60, "MOVE_TO", 2, 1) })
check("a battered city is not shelter: the leg is held", ops(60), "")

-- The Settler stands inside the Swordsman's envelope and every open tile it
-- can reach is covered too; the city beside it is the escape.
reset()
ourCity(0, 1)
host.units[61] = { id = 61, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.barbarians[111] = { id = 111, kind = "UNIT_SWORDSMAN", x = 2, y = 2, moves = 0 }
host.paths["61:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
host.paths["61:" .. plotIndex(0, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(0, 1) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(61, "MOVE_TO", 1, 2) })
check("own city shelter: a cornered Settler escapes into our city", ops(61), "UNITOPERATION_MOVE_TO@0,1")
check("own city shelter: the escape names the city",
	has(lastEvent("settler_capture_escape"), '"settler":61')
	and has(lastEvent("settler_capture_escape"), '"sent":[0,1]'), true)
host.cities[1] = nil
terrainPlots[plotIndex(0, 1)] = nil
host.ops = {}
applyOrders(player, PID, 7, { row(61, "MOVE_TO", 1, 2) })
-- Without the city, (0,1) is still two tiles from the Swordsman where the
-- Settler's own tile is one: the less exposed tile is taken, not a hold.
check("without the city the cornered Settler steps off the doorstep", ops(61), "UNITOPERATION_MOVE_TO@0,1")
check("without the city the step is a lesser escape, not shelter",
	has(lastEvent("settler_capture_escape"), '"lesser":true'), true)

-- Standing in our city, a Settler whose leg is covered stays put: the city is
-- not an exposed tile to flee from, even when an open tile is safe.
reset()
ourCity(2, 2)
host.units[62] = { id = 62, kind = "UNIT_SETTLER", x = 2, y = 2, moves = 2 }
host.barbarians[112] = { id = 112, kind = "UNIT_SWORDSMAN", x = 4, y = 2, moves = 0 }
host.paths["62:" .. plotIndex(3, 2)] = {
	plots = { plotIndex(2, 2), plotIndex(3, 2) }, turns = { 0, 1 } }
host.paths["62:" .. plotIndex(0, 2)] = {
	plots = { plotIndex(2, 2), plotIndex(1, 2), plotIndex(0, 2) }, turns = { 0, 1, 1 } }
applyOrders(player, PID, 7, { row(62, "MOVE_TO", 3, 2) })
check("own city shelter: a Settler in our city keeps it", ops(62), "")
check("own city shelter: the covered leg is still held",
	has(lastEvent("settler_barbarian_combat_capture_hold"), '"settler":62'), true)
check("own city shelter: no escape out of the city", lastEvent("settler_capture_escape"), nil)

-- At Seoul (20261222T075415Z, turn 61) a Slinger beside an undamaged city
-- pinned multiple defenders to an unlinked Settler with no move in the frame.
for _, case in ipairs({
	{ name = "half health", damage = 100, leaves = true },
	{ name = "below half", damage = 101 },
	{ name = "unknown health", unreadable = true },
	{ name = "rival city", rival = true },
	{ name = "linked Settler", formation = 2 },
	{ name = "unknown formation", formation_unknown = true },
}) do
	reset()
	ourCity(2, 2, case.damage)
	if case.unreadable then terrainPlots[plotIndex(2, 2)].district = nil end
	if case.rival then host.cities = {}; terrainPlots[plotIndex(2, 2)] = cityPlot(1) end
	host.units[70] = { id = 70, kind = "UNIT_SETTLER", x = 2, y = 2, moves = 2,
		formation_count = case.formation, formation_unknown = case.formation_unknown }
	host.units[71] = { id = 71, kind = "UNIT_HORSEMAN", x = 2, y = 2, moves = 4 }
	host.barbarians[114] = { id = 114, kind = "UNIT_SLINGER", x = 3, y = 1, moves = 0 }
	host.paths["71:" .. plotIndex(1, 1)] = {
		plots = { plotIndex(2, 2), plotIndex(1, 1) }, turns = { 0, 1 } }
	applyOrders(player, PID, 7, { row(71, "MOVE_TO", 1, 1) })
	check("earlier-frame defender, " .. case.name, ops(71),
		case.leaves and "UNITOPERATION_MOVE_TO@1,1" or "")
end

-- A dangerous joint leg still stops both travellers. A third unit at the
-- same city with a different destination remains free to move.
reset()
ourCity(2, 2)
host.units[70] = { id = 70, kind = "UNIT_SETTLER", x = 2, y = 2, moves = 2 }
host.units[71] = { id = 71, kind = "UNIT_WARRIOR", x = 2, y = 2, moves = 2 }
host.units[72] = { id = 72, kind = "UNIT_ARCHER", x = 2, y = 2, moves = 2 }
host.barbarians[114] = { id = 114, kind = "UNIT_SLINGER", x = 3, y = 1, moves = 0 }
for id, x in pairs({ [70] = 3, [71] = 3, [72] = 1 }) do
	host.paths[id .. ":" .. plotIndex(x, 2)] = {
		plots = { plotIndex(2, 2), plotIndex(x, 2) }, turns = { 0, 1 } }
end
applyOrders(player, PID, 7, { row(70, "MOVE_TO", 3, 2), row(71, "MOVE_TO", 3, 2), row(72, "MOVE_TO", 1, 2) })
check("own city shelter: unsafe departure held", ops(70), "")
check("own city shelter: matching escort held", ops(71), "")
check("own city shelter: unrelated defender moves", ops(72), "UNITOPERATION_MOVE_TO@1,2")

-- Majapahit, turn 50: the Warrior has its own first step, then a
-- second one to the Settler's refused destination. The first can land
-- without opening the second. A later order assumes the second landed.
reset()
ourCity(2, 2)
host.units[70] = { id = 70, kind = "UNIT_SETTLER", x = 2, y = 2, moves = 2 }
host.units[71] = { id = 71, kind = "UNIT_WARRIOR", x = 2, y = 2, moves = 2 }
host.barbarians[114] = { id = 114, kind = "UNIT_SLINGER", x = 3, y = 1, moves = 0 }
for _, id in ipairs({70, 71}) do
	host.paths[id .. ":" .. plotIndex(3, 2)] = {
		plots = { plotIndex(2, 2), plotIndex(3, 2) }, turns = { 0, 1 } }
end
host.paths["71:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(2, 2), plotIndex(2, 1) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(70, "MOVE_TO", 3, 2), row(71, "MOVE_TO", 2, 1),
	row(71, "MOVE_TO", 3, 2), row(71, "FORTIFY") })
check("queued escort: Settler stays", ops(70), "")
check("queued escort: independent first step", ops(71), "UNITOPERATION_MOVE_TO@2,1")
host.units[71].y = 1
for _ = 1, 4 do queue.drain(player, PID, 7) end
check("queued escort: no second step or dependent order", ops(71), "UNITOPERATION_MOVE_TO@2,1")
check("queued escort: no outstanding orders", queue.pendingCount(), 0)
check("queued escort: both holds counted",
	has(lastEvent("orders"), '"settler_barbarian_combat_capture_hold":2'), true)
check("queued escort: the dependent order is refused",
	has(lastEvent("orders"), '"queue_prior_refused":1'), true)

-- The same rejected departure needs no rescue from an adjacent defender.
reset()
ourCity(2, 2)
host.units[70] = { id = 70, kind = "UNIT_SETTLER", x = 2, y = 2, moves = 2 }
host.units[72] = { id = 72, kind = "UNIT_ARCHER", x = 1, y = 2, moves = 2 }
host.barbarians[114] = { id = 114, kind = "UNIT_SLINGER", x = 3, y = 1, moves = 0 }
host.paths["70:" .. plotIndex(3, 2)] = {
	plots = { plotIndex(2, 2), plotIndex(3, 2) }, turns = { 0, 1 } }
host.paths["72:" .. plotIndex(2, 2)] = {
	plots = { plotIndex(1, 2), plotIndex(2, 2) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(70, "MOVE_TO", 3, 2) })
check("own city shelter: Settler stays inside without escort", ops(70), "")
check("own city shelter: idle defender fortifies in place", ops(72), "UNITOPERATION_FORTIFY@nil,nil")
check("own city shelter: no rescue event", lastEvent("settler_barbarian_combat_guard_rescue"), nil)

-- The scout hold reads the same shelter.
reset()
ourCity(1, 2)
host.units[63] = { id = 63, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.barbarians[113] = { id = 113, kind = "UNIT_SCOUT", x = 2, y = 3, moves = 0 }
host.paths["63:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(63, "MOVE_TO", 1, 2) })
check("own city shelter: a scout does not hold a leg into our city", ops(63), "UNITOPERATION_MOVE_TO@1,2")

-- A Builder gets the same shelter. Live run 20261217T010130Z t99: one step
-- from its city with a Man-at-Arms two tiles off, its walk in was refused and
-- it was captured where it stood. A battered city and a rival's are no shelter.
for _, case in ipairs({
	{ name = "healthy city", damage = 0, sent = true },
	{ name = "healthy city, ranged ship", damage = 0, kind = "UNIT_QUADRIREME", sent = true },
	{ name = "battered city", damage = 120 },
	{ name = "rival city", rival = true },
}) do
	reset()
	ourCity(2, 1, case.damage)
	if case.rival then
		host.cities[1] = nil
		terrainPlots[plotIndex(2, 1)] = cityPlot(PID + 1)
	end
	host.units[68] = { id = 68, kind = "UNIT_BUILDER", x = 1, y = 1, moves = 2 }
	host.barbarians[111] = { id = 111, kind = case.kind or "UNIT_SWORDSMAN", x = 4, y = 1, moves = 0 }
	host.paths["68:" .. plotIndex(2, 1)] = {
		plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
	applyOrders(player, PID, 7, { row(68, "MOVE_TO", 2, 1) })
	check("own city shelter: Builder, " .. case.name, ops(68),
		case.sent and "UNITOPERATION_MOVE_TO@2,1" or "")
end
reset()
ourCity(0, 1)
host.units[69] = { id = 69, kind = "UNIT_BUILDER", x = 1, y = 1, moves = 2 }
host.barbarians[112] = { id = 112, kind = "UNIT_SWORDSMAN", x = 2, y = 1, moves = 0 }
for _, x in ipairs({ 0, 2 }) do
	host.paths["69:" .. plotIndex(x, 1)] = { plots = { plotIndex(1, 1), plotIndex(x, 1) }, turns = { 0, 1 } }
end
applyOrders(player, PID, 7, { row(69, "MOVE_TO", 2, 1) })
check("own city shelter: a cornered Builder escapes into our city", ops(69), "UNITOPERATION_MOVE_TO@0,1")
CityManager = savedCityManager

-- A co-located guard can be queued in an earlier combat frame than the
-- Settler's later safety row.  Keep that guard on the exposed current tile;
-- otherwise it leaves first and the Settler is captured before its held row
-- is even visible to the host bridge.
reset()
host.units[54] = { id = 54, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.units[55] = { id = 55, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.barbarians[105] = { id = 105, kind = "UNIT_WARRIOR", x = 1, y = 3, moves = 0 }
host.paths["55:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(55, "MOVE_TO", 2, 1) })
check("earlier-frame guard stays with exposed settler", ops(55), "")
check("earlier-frame guard hold names both units",
	has(lastEvent("settler_barbarian_combat_guard_hold"), '"settler":54')
	and has(lastEvent("settler_barbarian_combat_guard_hold"), '"guard":55'), true)
check("earlier-frame guard hold is counted", has(lastEvent("orders"),
	'"settler_barbarian_combat_guard_held":1'), true)

-- Without a queue the second move is dispatched independently. With a
-- queue, the second move stays held when the first order succeeds.
do
	local saved = config.OrderQueue
	for _, enabled in ipairs({false, true}) do
		reset()
		config.OrderQueue = enabled
		host.units[54] = { id = 54, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
		host.units[55] = { id = 55, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
		host.barbarians[105] = { id = 105, kind = "UNIT_WARRIOR", x = 1, y = 3, moves = 0 }
		for _, x in ipairs({0, 2}) do
			host.paths["55:" .. plotIndex(x, 1)] = {
				plots = { plotIndex(1, 1), plotIndex(x, 1) }, turns = { 0, 1 } }
		end
		local first = enabled and row(55, "FORTIFY") or row(55, "MOVE_TO", 2, 1)
		applyOrders(player, PID, 7, { first, row(55, "MOVE_TO", 0, 1) })
		for _ = 1, 4 do queue.drain(player, PID, 7) end
		check("guard holds through both orders, queue " .. tostring(enabled), ops(55),
			enabled and "UNITOPERATION_FORTIFY@nil,nil" or "")
		check("one guard held, queue " .. tostring(enabled), board.stats.settler_barbarian_combat_guard_held, 1)
	end
	config.OrderQueue = saved
end

-- A nearby guard that already has an unrelated order is deliberately not
-- overwritten.  The conservative result is observable: no rescue event or
-- shadow row, and the guard keeps the route the planner supplied.
reset()
host.units[49] = { id = 49, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.units[50] = { id = 50, kind = "UNIT_WARRIOR", x = 2, y = 1, moves = 2 }
host.barbarians[96] = { id = 96, kind = "UNIT_MAN_AT_ARMS", x = 2, y = 2, moves = 2 }
host.paths["49:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
host.paths["50:" .. plotIndex(3, 1)] = {
	plots = { plotIndex(2, 1), plotIndex(3, 1) }, turns = { 0, 1 } }
local noOverwriteRows = { row(49, "MOVE_TO", 1, 2), row(50, "MOVE_TO", 3, 1) }
applyOrders(player, PID, 7, noOverwriteRows)
check("visible combat no-overwrite: setter stays out of capture leg", ops(49), "")
check("visible combat no-overwrite: guard keeps its supplied route", ops(50), "UNITOPERATION_MOVE_TO@3,1")
check("visible combat no-overwrite: no rescue is synthesized", lastEvent("settler_barbarian_combat_guard_rescue"), nil)
check("visible combat no-overwrite: rescue counter stays zero", has(lastEvent("orders"), '"settler_barbarian_combat_guard_rescued":0'), true)

-- Two identical views. A road beyond the civilian's sight changes only
-- the host's answer for a visible Warrior three tiles from the destination.
for _, kind in ipairs({ "UNIT_SETTLER", "UNIT_BUILDER" }) do
	local function approach(road, hidden, distance)
		reset()
		host.units[51] = { id = 51, kind = kind, x = 1, y = 1, moves = 2 }
		local raider = 2 + distance
		host.barbarians[102] = { id = 102, kind = "UNIT_WARRIOR", x = raider, y = 1, moves = 0 }
		host.paths["51:" .. plotIndex(2, 1)] = {
			plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
		if hidden then host.hidden[hidden .. ":1"] = true end
		if road then
			local path = { plots = {}, turns = {} }
			for x = raider, 2, -1 do
				path.plots[#path.plots + 1] = plotIndex(x, 1)
				path.turns[#path.turns + 1] = x == raider and 0 or 1
			end
			host.paths["102:" .. plotIndex(2, 1)] = path
		end
		applyOrders(player, PID, 7, { row(51, "MOVE_TO", 2, 1) })
		return ops(51)
	end
	local absent = approach(false, 4, 3)
	check(kind .. " out of ordinary reach", absent, "UNITOPERATION_MOVE_TO@2,1")
	check(kind .. " unseen road cannot change the decision", approach(true, 4, 3), absent)
	check(kind .. " any unseen intermediate step makes a route unproven", approach(true, 3, 3), absent)
	check(kind .. " visible road still protects the civilian", approach(true, nil, 3), "")
	check(kind .. " normal movement range still protects through fog", approach(true, 3, 2), "")
	local locate = Map.GetPlotByIndex
	Map.GetPlotByIndex = function(index)
		if index == plotIndex(4, 1) then return nil end
		return locate(index)
	end
	check(kind .. " no evidence from a missing intermediate plot", approach(true, nil, 3), absent)
	Map.GetPlotByIndex = locate
end

-- A combat unit can capture from more than one plot away on its next turn.
-- The live horse-archer loss at t43 used this geometry: the staggered-hex
-- distance was two, so an adjacency-only check let the Settler step onto the
-- exact tile the horse archer could enter.  Prefer the host path proof even
-- when the hostile has already spent its current-turn movement.
reset()
host.units[51] = { id = 51, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.barbarians[102] = { id = 102, kind = "UNIT_HORSEMAN", x = 4, y = 1, moves = 0 }
host.paths["51:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
host.paths["102:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(4, 1), plotIndex(3, 1), plotIndex(2, 1) }, turns = { 0, 1, 1 } }
applyOrders(player, PID, 7, { row(51, "MOVE_TO", 2, 1) })
check("two-step combat reach: setter stays out of capture leg", ops(51), "")
check("two-step combat reach: host path names the threat", has(lastEvent("settler_barbarian_combat_capture_hold"), '"hostile":102')
	and has(lastEvent("settler_barbarian_combat_capture_hold"), '"hostile_reach":"path"'), true)

-- If the host cannot answer an enemy path to a civilian-occupied plot, the
-- conservative BaseMoves/distance fallback still holds a normal two-move
-- barbarian rather than accepting a false-safe leg.
reset()
host.units[52] = { id = 52, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.barbarians[103] = { id = 103, kind = "UNIT_HORSEMAN", x = 4, y = 1, moves = 0 }
host.paths["52:" .. plotIndex(2, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(52, "MOVE_TO", 2, 1) })
check("two-step fallback reach: setter stays out of capture leg", ops(52), "")
check("two-step fallback reach: distance names the threat", has(lastEvent("settler_barbarian_combat_capture_hold"), '"hostile":103')
	and has(lastEvent("settler_barbarian_combat_capture_hold"), '"hostile_reach":"base_moves"'), true)

-- A galley's distance-only envelope cannot capture a civilian on ordinary
-- land. This false threat redirected the t29 settler in 20260909T064545Z.
-- Keep native path proof and water/city/district or unknown-terrain behavior.
for _, case in ipairs({
 { name = "plain land", water = false, city = false, district = -1, held = false },
 { name = "water", water = true, city = false, district = -1, held = true },
 { name = "city", water = false, city = true, district = -1, held = true },
 { name = "canal", water = false, city = false, district = 5, held = true },
 { name = "wonder", water = false, city = false, district = 6, held = true },
 { name = "land district", water = false, city = false, district = 4, held = false },
 { name = "unnamed district", water = false, city = false, district = 9, held = true },
 { name = "unknown", held = true },
 { name = "native path", water = false, city = false, district = -1, path = true, held = true },
}) do
 reset()
 host.units[53] = { id = 53, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
 host.barbarians[104] = { id = 104, kind = "UNIT_GALLEY", x = 4, y = 1, moves = 0 }
 if case.water ~= nil then
  terrainPlots[plotIndex(2, 1)] = {
   IsWater = function() return case.water end,
   IsCity = function() return case.city end,
   GetDistrictType = function() return case.district end,
  }
 end
 host.paths["53:" .. plotIndex(2, 1)] = {
  plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
 if case.path then
  host.paths["104:" .. plotIndex(2, 1)] = {
   plots = { plotIndex(4, 1), plotIndex(3, 1), plotIndex(2, 1) }, turns = { 0, 1, 1 } }
 end
 applyOrders(player, PID, 7, { row(53, "MOVE_TO", 2, 1) })
 check("naval capture " .. case.name, ops(53), case.held and "" or "UNITOPERATION_MOVE_TO@2,1")
end

-- A visible combat unit outside the adjacent-capture geometry does not freeze
-- normal expansion movement.
reset()
host.units[39] = { id = 39, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.barbarians[98] = { id = 98, kind = "UNIT_WARRIOR", x = 4, y = 4, moves = 2 }
host.paths["39:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(39, "MOVE_TO", 1, 2) })
check("distant combat: setter still moves", ops(39), "UNITOPERATION_MOVE_TO@1,2")

-- A proven co-located escort may make the exact same leg, including the
-- synthesized row from the existing host escort reconciliation.
reset()
host.cities[1] = { x = 1, y = 1 }
host.units[34] = { id = 34, kind = "UNIT_SETTLER", x = 1, y = 1, moves = 2 }
host.units[35] = { id = 35, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.barbarians[94] = { id = 94, kind = "UNIT_SCOUT", x = 2, y = 3, moves = 0 }
host.paths["34:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
host.paths["35:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(34, "MOVE_TO", 1, 2) })
check("proven escort: guard shares exposed leg", ops(35), "UNITOPERATION_MOVE_TO@1,2")
check("proven escort: setter still moves", ops(34), "UNITOPERATION_MOVE_TO@1,2")
check("proven escort: no scout capture hold", lastEvent("settler_scout_capture_hold"), nil)

-- Builders are civilians too.  A Builder leaving a city for a tile inside a
-- visible barbarian combat unit's next-turn reach must not be accepted merely
-- because the host can execute the MOVE_TO.
-- The same naval terrain exception already used for Settlers applies to
-- Builders. Native 20261102T202907Z t96 held a land Iron approach for a Caravel.
for _, navalKind in ipairs({ "UNIT_GALLEY", "UNIT_CARAVEL" }) do
	for _, case in ipairs({
		{ name = "plain land", water = false, city = false, district = -1, held = false },
		{ name = "water", water = true, city = false, district = -1, held = true },
		{ name = "city", water = false, city = true, district = -1, held = true },
		{ name = "canal", water = false, city = false, district = 5, held = true },
		{ name = "wonder", water = false, city = false, district = 6, held = true },
		{ name = "land district", water = false, city = false, district = 4, held = false },
		{ name = "unnamed district", water = false, city = false, district = 9, held = true },
		{ name = "unknown", held = true },
		{ name = "native path", water = false, city = false, district = -1, path = true, held = true },
		{ name = "raid ability", water = false, city = false, district = -1,
			abilities = { "ABILITY_COASTAL_RAID" }, held = true },
		{ name = "melee raid ability", water = false, city = false, district = -1,
			abilities = { "ABILITY_MELEE_COASTAL_RAID" }, held = true },
		{ name = "unknown ability read", water = false, city = false, district = -1,
			ability_unknown = true, held = true },
		{ name = "unknown ability metadata", water = false, city = false, district = -1,
			abilities = { "ABILITY_TEST_UNKNOWN" }, held = true },
		{ name = "non-raiding ability", water = false, city = false, district = -1,
			abilities = { "ABILITY_TEST_PASSIVE" }, held = false },
	}) do
		reset()
		host.cities[1] = { x = 1, y = 1 }
		host.units[61] = { id = 61, kind = "UNIT_BUILDER", x = 1, y = 1, moves = 2 }
		host.barbarians[107] = { id = 107, kind = navalKind, x = 4, y = 1, moves = 0,
			abilities = case.abilities, ability_unknown = case.ability_unknown }
		if case.water ~= nil then
			terrainPlots[plotIndex(2, 1)] = {
				IsWater = function() return case.water end,
				IsCity = function() return case.city end,
				GetDistrictType = function() return case.district end,
			}
		end
		host.paths["61:" .. plotIndex(2, 1)] = {
			plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
		if case.path then
			host.paths["107:" .. plotIndex(2, 1)] = {
				plots = { plotIndex(4, 1), plotIndex(3, 1), plotIndex(2, 1) }, turns = { 0, 1, 1 } }
		end
		applyOrders(player, PID, 7, { row(61, "MOVE_TO", 2, 1) })
		check("builder naval capture " .. navalKind .. " " .. case.name,
			ops(61), case.held and "" or "UNITOPERATION_MOVE_TO@2,1")
	end
end

-- Exact coordinates and unit types from the native t96 hold. The destination
-- export is owned desert hills with Iron, no city center or placed district.
reset()
host.units[2490377] = { id = 2490377, kind = "UNIT_BUILDER", x = 26, y = 31, moves = 2 }
host.barbarians[8519700] = { id = 8519700, kind = "UNIT_CARAVEL", x = 29, y = 31, moves = 0 }
terrainPlots[plotIndex(27, 31)] = {
	IsWater = function() return false end,
	IsCity = function() return false end,
	GetDistrictType = function() return -1 end,
}
host.paths["2490377:" .. plotIndex(27, 31)] = {
	plots = { plotIndex(26, 31), plotIndex(27, 31) }, turns = { 0, 1 } }
applyOrders(player, PID, 96, { row(2490377, "MOVE_TO", 27, 31) })
check("native Caravel distance hold permits land Builder approach",
	ops(2490377), "UNITOPERATION_MOVE_TO@27,31")
check("native Caravel land clear records the observed capability decision",
	has(lastEvent("builder_naval_land_clear"), '"hostile":8519700')
	and has(lastEvent("builder_naval_land_clear"), '"reason":"known_no_raiding_ability"'), true)

-- Multiple Builder rows and the stationary pass can ask the same ship
-- about the same plot. A replan in the same turn may nevertheless observe a
-- different trait ability or a new positive native path, so no memo escapes
-- this pre-actuation pass.
do
	reset()
	host.cities[1] = { x = 1, y = 1 }
	host.units[61] = { id = 61, kind = "UNIT_BUILDER", x = 1, y = 1, moves = 2 }
	host.units[62] = { id = 62, kind = "UNIT_BUILDER", x = 2, y = 1, moves = 2 }
	host.barbarians[107] = { id = 107, kind = "UNIT_GALLEY", x = 4, y = 1, moves = 0,
		abilities = { "ABILITY_TEST_PASSIVE" } }
	for _, pos in ipairs({ plotIndex(2, 1), plotIndex(3, 1) }) do
		terrainPlots[pos] = {
			IsWater = function() return false end,
			IsCity = function() return false end,
			GetDistrictType = function() return -1 end,
		}
		host.paths["61:" .. pos] = { plots = { plotIndex(1, 1), pos }, turns = { 0, 1 } }
	end
	local function sameRows()
		return { row(61, "MOVE_TO", 2, 1), row(61, "MOVE_TO", 2, 1), row(61, "MOVE_TO", 3, 1) }
	end
	local function landClears()
		local count = 0
		for _, line in ipairs(LOG) do
			if has(line, '"kind":"builder_naval_land_clear"') then count = count + 1 end
		end
		return count
	end
	local rows = sameRows()
	board.holdVisibleBuilderCaptureLegs(PID, 96, rows)
	check("same board Builder probe: shared plot path read once", host.pathReads["107:102"], 1)
	check("same board Builder probe: distinct plot checked", host.pathReads["107:103"], 1)
	check("same board Builder probe: one capability query across plots", host.abilityReads[107], 1)
	check("same board Builder probe: one land-clear witness per ship and plot", landClears(), 2)
	check("same board Builder probe: two reach checks reused", board.stats.builder_threat_reach_probes_shared, 2)
	check("same board Builder probe: one distinct-plot capability query reused",
		board.stats.builder_naval_ability_queries_shared, 1)
	check("same board Builder probe: safe route stays open", rows[1]._civvis_builder_barbarian_capture_hold, nil)

	host.barbarians[107].abilities = { "ABILITY_COASTAL_RAID" }
	rows = sameRows()
	board.holdVisibleBuilderCaptureLegs(PID, 96, rows)
	check("new same-turn batch: naval path reread", host.pathReads["107:102"], 2)
	check("new same-turn batch: ability reread", host.abilityReads[107], 2)
	check("new same-turn batch: raider holds the Builder", rows[1]._civvis_builder_barbarian_capture_hold, true)
	check("new same-turn batch: duplicates are still held", rows[2]._civvis_builder_barbarian_capture_hold, true)
	check("new same-turn batch: no carried capability reuse count",
		board.stats.builder_naval_ability_queries_shared, nil)

	host.barbarians[107].abilities = { "ABILITY_TEST_PASSIVE" }
	host.paths["107:102"] = { plots = { 104, 103, 102 }, turns = { 0, 1, 1 } }
	rows = sameRows()
	board.holdVisibleBuilderCaptureLegs(PID, 96, rows)
	check("new positive path outranks the land exception", rows[1]._civvis_builder_barbarian_capture_hold, true)
	check("new positive path is actually queried", host.pathReads["107:102"], 3)
	check("positive path returns without an ability lookup", host.abilityReads[107], 2)

	host.paths["107:102"] = nil
	host.barbarians[107].ability_unknown = true
	rows = sameRows()
	board.holdVisibleBuilderCaptureLegs(PID, 96, rows)
	check("unknown capability stays conservative", rows[1]._civvis_builder_barbarian_capture_hold, true)
	check("an unknown capability is read once in its batch", host.abilityReads[107], 3)
	host.barbarians[107].ability_unknown = false
	rows = sameRows()
	board.holdVisibleBuilderCaptureLegs(PID, 96, rows)
	check("recovered capability is read again in the next batch", host.abilityReads[107], 4)
	check("recovered non-raider does not leave a stale hold", rows[1]._civvis_builder_barbarian_capture_hold, nil)
	applyOrders(player, PID, 96, sameRows())
	check("orders receipt exposes only this batch's shared probes",
		has(lastEvent("orders"), '"builder_threat_reach_probes_shared":2')
		and has(lastEvent("orders"), '"builder_naval_ability_queries_shared":1'), true)
	host.barbarians = {}
	applyOrders(player, PID, 96, {})
	check("a subsequent empty batch has no stale cache counts",
		not has(lastEvent("orders"), '"builder_threat_reach_probes_shared"')
		and not has(lastEvent("orders"), '"builder_naval_ability_queries_shared"'), true)
end

-- Civ VI is asked for the way of a barbarian only if two turns of its moves can bring it
-- there: on rails at a quarter of a move a plot, at sea at a whole one.
for _, case in ipairs({
	{ "UNIT_WARRIOR", 2, 17 }, { "UNIT_HORSEMAN", 4, 33 }, { "UNIT_GALLEY", 3, 7 },
}) do
	for civilian, hold in pairs({ UNIT_BUILDER = "holdVisibleBuilderCaptureLegs",
			UNIT_SETTLER = "holdVisibleBarbarianCombatCaptureLegs" }) do
		local kind, moves, range = case[1], case[2], case[3]
		local function asked(distance, max)
			reset()
			host.units[63] = { id = 63, kind = civilian, x = 1, y = 1, moves = 2 }
			host.barbarians[108] = { id = 108, kind = kind, x = 2 + distance, y = 1, moves = 0, max_moves = max }
			host.paths["63:" .. plotIndex(2, 1)] = {
				plots = { plotIndex(1, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
			host.paths["108:" .. plotIndex(2, 1)] = {
				plots = { plotIndex(2 + distance, 1), plotIndex(2, 1) }, turns = { 0, 1 } }
			local rows = { row(63, "MOVE_TO", 2, 1) }
			board[hold](PID, 96, rows)
			return host.pathReads["108:" .. plotIndex(2, 1)] ~= nil
		end
		local what = kind .. " and a " .. civilian .. ": "
		check(what .. "asked at the end of its range", asked(range, moves), true)
		check(what .. "not asked beyond it", asked(range + 1, moves), false)
		check(what .. "asked while its moves are unknown", asked(range + 1, nil), true)
	end
end

reset()
host.cities[1] = { x = 1, y = 1 }
host.units[60] = { id = 60, kind = "UNIT_BUILDER", x = 1, y = 1, moves = 2 }
host.barbarians[106] = { id = 106, kind = "UNIT_WARRIOR", x = 2, y = 3, moves = 2 }
host.paths["60:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(60, "MOVE_TO", 1, 2) })
check("visible combat: builder stays out of capture leg", ops(60), "")
check("visible combat: builder hold names the hostile", has(lastEvent("builder_barbarian_capture_hold"),
	'"builder":60') and has(lastEvent("builder_barbarian_capture_hold"), '"hostile":106'), true)
check("visible combat: builder hold is an explicit refusal", has(lastEvent("orders"),
	'builder_barbarian_capture_hold'), true)
check("visible combat: builder hold is counted", has(lastEvent("orders"),
	'"builder_barbarian_capture_held":1'), true)

-- 22. A Warrior at (9,7) has just one two-step route to (7,7).
-- At (8,8) it can also go through (7,8). Use the fake map's axial edges.
do
	local previous, strength = Map.GetPlotDistance, REAL_STRENGTH.UNIT_WARRIOR
	Map.GetPlotDistance = function(x, y, a, b)
		return math.max(math.abs(x-a), math.abs(y-b), math.abs(x-a+y-b))
	end
	REAL_STRENGTH.UNIT_WARRIOR = {20, 0, 0, 2, "PROMOTION_CLASS_MELEE"}
	local function ground(x, y, cost, route)
		terrainPlots[plotIndex(x, y)] = {
			IsWater = function() return false end,
			IsImpassable = function() return false end,
			GetRouteType = function() return route or -1 end,
			GetMovementCost = function() return cost end,
		}
	end
	local function peak(x, y, improvement)
		ground(x, y, 1)
		local plot = terrainPlots[plotIndex(x, y)]
		plot.IsImpassable = function() return true end
		plot.IsMountain = function() return true end
		plot.GetImprovementType = function() return improvement end
	end
	local function leg(kind, change)
		reset()
		host.cities[1] = { x = 6, y = 7 }
		host.units[60] = { id = 60, kind = kind, x = 6, y = 7, moves = 2 }
		local foe = { id = 106, kind = "UNIT_WARRIOR", x = 9, y = 7, moves = 0, max_moves = 2,
			level = 1, embarked = false, abilities = {"ABILITY_ANTI_SPEAR"} }
		host.barbarians[106] = foe
		host.paths["60:707"] = { plots = {706, 707}, turns = {0, 1} }
		ground(7,7,1); ground(8,7,2); ground(9,7,1); ground(8,8,1); ground(7,8,1)
		if change then change(foe) end
		applyOrders(player, PID, 7, { row(60, "MOVE_TO", 7, 7) })
		return ops(60)
	end
	for _, kind in ipairs({"UNIT_SETTLER", "UNIT_BUILDER"}) do
		local function cross(label, change, allowed)
			check(kind .. " " .. label, leg(kind, change), allowed and "UNITOPERATION_MOVE_TO@7,7" or "")
		end
		cross("the only first step costs the whole turn", nil, true)
		check(kind .. " reports the stopped raider", has(lastEvent("civilian_rough_approach"), '"hostile":106'), true)
		cross("one cheap approach", function(u) u.x, u.y = 8, 8 end)
		cross("both approaches cost the turn", function(u) u.x, u.y = 8, 8; ground(7,8,3) end, true)
		cross("host confirms an attack path", function()
			host.paths["106:707"] = { plots = {709,708,707}, turns = {0,1,1} }
		end)
		check(kind .. " positive path skips the terrain check", lastEvent("civilian_rough_approach"), nil)
		cross("second attacker reaches it", function()
			host.barbarians[107] = { id = 107, kind = "UNIT_WARRIOR", x = 7, y = 8, moves = 0 }
		end)
		cross("ordinary plain", function() ground(8,7,1) end)
		cross("road", function() ground(8,7,2,0) end)
		cross("road at raider", function() ground(9,7,1,1) end)
		cross("road at destination", function() ground(7,7,1,2) end)
		cross("unknown route", function() terrainPlots[708].GetRouteType = nil end)
		cross("unseen first step", function() host.hidden["8:7"] = true end)
		cross("unseen destination", function() host.hidden["7:7"] = true end)
		cross("missing movement cost", function() ground(8,7,nil) end)
		cross("impassable with an unknown shortcut", function() terrainPlots[708].IsImpassable = function() return true end end)
		cross("bare mountain blocks the only approach", function() peak(8,7,-1) end, true)
		cross("mountain beside a cheap approach", function(u)
			u.x, u.y = 8, 8; peak(8,7,-1)
		end)
		cross("mountain beside a hill", function(u)
			u.x, u.y = 8, 8; peak(8,7,-1); ground(7,8,2)
		end, true)
		cross("two bare mountains", function(u)
			u.x, u.y = 8, 8; peak(8,7,-1); peak(7,8,-1)
		end, true)
		cross("mountain tunnel", function() peak(8,7,0) end)
		cross("unknown mountain improvement", function() peak(8,7,nil) end)
		cross("missing improvement API", function() peak(8,7,-1); terrainPlots[708].GetImprovementType = nil end)
		cross("unconfirmed impassability", function() peak(8,7,-1); terrainPlots[708].IsImpassable = function() return nil end end)
		cross("mountain at destination", function() peak(7,7,-1) end)
		cross("unknown route at the peak", function() peak(8,7,-1); terrainPlots[708].GetRouteType = nil end)
		cross("unseen mountain", function() peak(8,7,-1); host.hidden["8:7"] = true end)
		cross("road on the mountain", function() peak(8,7,-1); terrainPlots[708].GetRouteType = function() return 1 end end)
		cross("host path across the mountain still wins", function()
			peak(8,7,-1)
			host.paths["106:707"] = { plots = {709,708,707}, turns = {0,1,1} }
		end)
		cross("another raider on our side of the mountain", function()
			peak(8,7,-1)
			host.barbarians[107] = { id = 107, kind = "UNIT_WARRIOR", x = 7, y = 8, moves = 0 }
		end)
		local east = DirectionTypes.DIRECTION_EAST
		cross("incomplete neighbours", function() DirectionTypes.DIRECTION_EAST = nil end)
		DirectionTypes.DIRECTION_EAST = east
		cross("extra movement", function(u) u.max_moves = 3 end)
		cross("unknown cost", function() ground(8,7,0/0) end)
		for _, opponent in ipairs({
			{ "UNIT_ARCHER", {15,25,2,2,"PROMOTION_CLASS_RANGED"}, "ABILITY_RANGED_ATTACK_DISTRICT_DEBUFF" },
			{ "UNIT_SPEARMAN", {25,0,0,2,"PROMOTION_CLASS_ANTI_CAVALRY"}, "ABILITY_ANTI_CAVALRY" },
		}) do
			local saved = REAL_STRENGTH[opponent[1]]
			REAL_STRENGTH[opponent[1]] = opponent[2]
			cross("standard " .. opponent[1], function(u)
				u.kind, u.abilities = opponent[1], {opponent[3]}
			end, true)
			REAL_STRENGTH[opponent[1]] = saved
		end
		cross("unknown ability", function(u) u.abilities = {"ABILITY_TEST_PASSIVE"} end)
		cross("unreadable abilities", function(u) u.ability_unknown = true end)
		cross("promoted raider", function(u) u.level = 2 end)
		cross("embarked raider", function(u) u.embarked = true end)
		cross("water crossing", function() terrainPlots[708].IsWater = function() return true end end)
		if kind == "UNIT_BUILDER" then
			cross("no confirmed Builder path", function() host.paths["60:707"] = nil end)
		end
	end
	Map.GetPlotDistance, REAL_STRENGTH.UNIT_WARRIOR = previous, strength
end

-- A civilian-occupied destination can make the host path query return no
-- answer even though Civ VI accepts the same MOVE_TO.  The geometric fallback
-- must still protect a Builder inside a visible barbarian combat envelope.
reset()
host.cities[1] = { x = 16, y = 17 }
host.units[65] = { id = 65, kind = "UNIT_BUILDER", x = 16, y = 18, moves = 2 }
host.units[66] = { id = 66, kind = "UNIT_WARRIOR", x = 15, y = 18, moves = 2 }
host.units[67] = { id = 67, kind = "UNIT_SETTLER", x = 15, y = 18, moves = 2 }
host.barbarians[110] = { id = 110, kind = "UNIT_SLINGER", x = 15, y = 17, moves = 0 }
-- No Builder path is registered: the fake host still accepts the operation,
-- which models the live occupied-tile path-probe failure.
applyOrders(player, PID, 32, { row(65, "MOVE_TO", 15, 18) })
check("occupied destination fallback: builder stays out of capture leg", ops(65), "")
check("occupied destination fallback: event names fallback", has(lastEvent("builder_barbarian_capture_hold"),
	'"builder_reach":"distance_fallback"'), true)

-- A later replan frame must not bypass a hold established by the first row
-- for the same Builder.
reset()
host.cities[1] = { x = 1, y = 1 }
host.units[64] = { id = 64, kind = "UNIT_BUILDER", x = 1, y = 1, moves = 2 }
host.barbarians[109] = { id = 109, kind = "UNIT_WARRIOR", x = 2, y = 3, moves = 2 }
host.paths["64:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(64, "MOVE_TO", 1, 2), row(64, "MOVE_TO", 1, 2) })
check("duplicate builder frame: every exposed row stays held", ops(64), "")
check("duplicate builder frame: both rows are refused", has(lastEvent("orders"),
	'"refused":2') and has(lastEvent("orders"), '"builder_barbarian_capture_hold":1')
	and has(lastEvent("orders"), '"queue_prior_refused":1'), true)

-- A travelling Builder already inside a visible combat envelope can retreat
-- when the host proves a safe two-move answer, rather than waiting in place.
reset()
host.units[61] = { id = 61, kind = "UNIT_BUILDER", x = 1, y = 2, moves = 2 }
host.barbarians[107] = { id = 107, kind = "UNIT_WARRIOR", x = 1, y = 4, moves = 0 }
host.paths["61:" .. plotIndex(1, 3)] = {
	plots = { plotIndex(1, 2), plotIndex(1, 3) }, turns = { 0, 1 } }
host.paths["61:" .. plotIndex(1, 1)] = {
	plots = { plotIndex(1, 2), plotIndex(1, 1) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(61, "MOVE_TO", 1, 3) })
check("exposed builder retreats to a safe neighbour", ops(61), "UNITOPERATION_MOVE_TO@1,1")
check("exposed builder escape keeps the original target", has(lastEvent("builder_capture_escape"),
	'"want":[1,3]') and has(lastEvent("builder_capture_escape"), '"sent":[1,1]'), true)
check("exposed builder escape is not counted as a hold", has(lastEvent("orders"),
	'"builder_barbarian_capture_held":0'), true)

-- On turn 106 two Builders escaped to (55,37) in the same batch. Only
-- one moved. On turn 82 a Settler and Builder both chose (63,11).
do
	local function flee(first, kind, alternative, scout)
		reset()
		host.barbarians[107] = { id = 107, kind = scout and "UNIT_SCOUT" or "UNIT_WARRIOR",
			x = 1, y = 4, moves = 0 }
		for i = 1, 2 do
			local id = 60 + i
			host.units[id] = { id = id, kind = (i == 1 or scout) and kind or "UNIT_BUILDER",
				x = i, y = 2, moves = 2 }
			local function path(x, y)
				host.paths[id .. ":" .. plotIndex(x, y)] = {
					plots = { plotIndex(i, 2), plotIndex(x, y) }, turns = { 0, 1 } }
			end
			path(i, 3)
			path(1, 1)
			if alternative then path(2, 1) end
		end
		applyOrders(player, PID, 7, {
			row(60 + first, "MOVE_TO", first, 3),
			row(63 - first, "MOVE_TO", 3 - first, 3),
		})
	end
	local move = "UNITOPERATION_MOVE_TO@"
	flee(1, "UNIT_BUILDER", true)
	check("first Builder takes the preferred escape", ops(61), move .. "1,1")
	check("other Builder takes the next clear escape", ops(62), move .. "2,1")
	flee(2, "UNIT_BUILDER", true)
	check("a new batch gives priority to its first Builder", ops(62), move .. "1,1")
	check("the later Builder yields regardless of ID", ops(61), move .. "2,1")
	flee(2, "UNIT_SETTLER", true)
	check("Settler safety runs before Builder safety", ops(61), move .. "1,1")
	check("Builder avoids the Settler's escape", ops(62), move .. "2,1")
	flee(2, "UNIT_SETTLER", true, true)
	check("first Settler escapes the Scout", ops(62), move .. "1,1")
	check("the second Settler gets a separate escape", ops(61), move .. "2,1")
	flee(1, "UNIT_BUILDER", false)
	check("the first Builder can still escape", ops(61), move .. "1,1")
	check("no path to a spare escape keeps the hold", ops(62), "")
end

-- On t75 of civvis-20261224T012700Z the Builder at (8,36) was held twice
-- and taken. Both moves left the Man-at-Arms one tile farther away. The
-- first entered the Archer's reach too; the second only faced the original
-- raider. The host could move the Builder, but gave no path for the raider.
do
	REAL_STRENGTH = {
		UNIT_MAN_AT_ARMS = { 45, 0, 0, 2 }, UNIT_ARCHER = { 15, 25, 2, 2 },
		UNIT_HORSEMAN = { 36, 0, 0, 4 },
	}
	local function cornered()
		reset()
		host.units[60] = { id = 60, kind = "UNIT_BUILDER", x = 8, y = 36, moves = 2 }
		host.barbarians[106] = { id = 106, kind = "UNIT_MAN_AT_ARMS", x = 7, y = 37, moves = 0 }
		host.paths["60:" .. plotIndex(8, 35)] = {
			plots = { plotIndex(8, 36), plotIndex(8, 35) }, turns = { 0, 1 } }
	end
	local function retreat()
		applyOrders(player, PID, 75, { row(60, "MOVE_TO", 8, 35) })
		return ops(60)
	end
	cornered()
	host.barbarians[107] = { id = 107, kind = "UNIT_ARCHER", x = 10, y = 38, moves = 0 }
	check("cornered Builder takes its step away", retreat(), "UNITOPERATION_MOVE_TO@8,35")
	check("a retreat records the remaining risk", has(lastEvent("builder_capture_retreat"),
		'"sent":[8,35]') and has(lastEvent("builder_capture_retreat"), '"hostile":106'), true)
	check("a retreat is not a clear escape", lastEvent("builder_capture_escape"), nil)
	check("a retreat releases the hold", lastEvent("builder_barbarian_capture_hold"), nil)

	cornered()
	host.paths["106:" .. plotIndex(8, 35)] = {
		plots = { plotIndex(7, 37), plotIndex(8, 36), plotIndex(8, 35) }, turns = { 0, 1, 1 } }
	check("a real path for the raider still vetoes the retreat", retreat(), "")
	cornered()
	host.paths = {}
	check("distance alone never sends the Builder", retreat(), "")
	cornered()
	host.barbarians[107] = { id = 107, kind = "UNIT_ARCHER", x = 8, y = 33, moves = 0 }
	check("retreat into a new threat stays held", retreat(), "")
	cornered()
	host.barbarians[107] = { id = 107, kind = "UNIT_ARCHER", x = 8, y = 34, moves = 0 }
	check("retreat toward another threat stays held", retreat(), "")
	cornered()
	host.barbarians[106].x, host.barbarians[106].y = 7, 36
	check("same exposure stays held", retreat(), "")
	cornered()
	host.barbarians[106].kind = "UNIT_HORSEMAN"
	check("a faster raider keeps the hold", retreat(), "")
	cornered()
	host.barbarians[106].kind = "UNIT_SCOUT"
	check("the Scout distance rule still holds", retreat(), "")
	cornered()
	host.units[60].formation_count = 2
	check("no solo retreat in formation", retreat(), "")
	cornered()
	host.units[60].formation_unknown = true
	check("formation must be known", retreat(), "")
	cornered()
	host.units[61] = { id = 61, kind = "UNIT_WARRIOR", x = 8, y = 36, moves = 0 }
	check("a stationary guard keeps its Builder", retreat(), "")
	cornered()
	host.cities[1] = { x = 8, y = 36 }
	check("the Builder keeps city shelter", retreat(), "")
	cornered()
	host.paths["60:" .. plotIndex(8, 34)] = {
		plots = { plotIndex(8, 36), plotIndex(8, 35), plotIndex(8, 34) }, turns = { 0, 1, 1 } }
	check("clear escape still comes first", retreat(), "UNITOPERATION_MOVE_TO@8,34")
	check("a clear escape needs no retreat", lastEvent("builder_capture_retreat"), nil)
	REAL_STRENGTH = {}
end

-- A host-proven co-located combat escort keeps an otherwise exposed Builder
-- mobile; the bridge must not turn a safe explicit escort into a freeze.
reset()
host.units[62] = { id = 62, kind = "UNIT_BUILDER", x = 1, y = 1, moves = 2 }
host.units[63] = { id = 63, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.barbarians[108] = { id = 108, kind = "UNIT_WARRIOR", x = 2, y = 3, moves = 2 }
host.paths["62:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
host.paths["63:" .. plotIndex(1, 2)] = {
	plots = { plotIndex(1, 1), plotIndex(1, 2) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(62, "MOVE_TO", 1, 2), row(63, "MOVE_TO", 1, 2) })
check("proven builder escort: builder still moves", ops(62), "UNITOPERATION_MOVE_TO@1,2")
check("proven builder escort: guard still moves", ops(63), "UNITOPERATION_MOVE_TO@1,2")
check("proven builder escort: no hold", lastEvent("builder_barbarian_capture_hold"), nil)

-- Live run civvis-20260909T143651Z, t15: the Builder at (49,37)
-- was refused a retreat to (49,36), while its stacked Scout left for (48,36).
-- A Slinger at (49,38) captured the now-uncovered Builder. No safe path is
-- supplied here, so the actuation floor must retain the existing protection.
reset()
host.units[72] = { id = 72, kind = "UNIT_BUILDER", x = 49, y = 37, moves = 2 }
host.units[73] = { id = 73, kind = "UNIT_SCOUT", x = 49, y = 37, moves = 3 }
host.barbarians[111] = { id = 111, kind = "UNIT_SLINGER", x = 49, y = 38, moves = 0 }
host.paths["72:" .. plotIndex(49, 36)] = {
	plots = { plotIndex(49, 37), plotIndex(49, 36) }, turns = { 0, 1 } }
applyOrders(player, PID, 15, { row(73, "MOVE_TO", 48, 36), row(72, "MOVE_TO", 49, 36) })
check("stranded builder: retreat remains held", ops(72), "")
check("stranded builder: scout cannot abandon it", ops(73), "")
check("stranded builder: guard refusal is named", has(lastEvent("orders"),
	'builder_barbarian_guard_hold'), true)
check("stranded builder: guard event identifies both units", has(lastEvent("builder_barbarian_guard_hold"),
	'"builder":72') and has(lastEvent("builder_barbarian_guard_hold"), '"guard":73'), true)
-- A subsequent same-turn replan may omit the Builder entirely. Re-evaluate
-- the live stack; protecting only the original batch would re-open the hole.
applyOrders(player, PID, 15, { row(73, "MOVE_TO", 49, 36) })
check("stranded builder: later guard-only frame stays held", ops(73), "")
applyOrders(player, PID, 15, { row(73, "CAPTURE", 49, 38) })
check("stranded builder: capture cannot abandon it", ops(73), "")
applyOrders(player, PID, 15, { row(73, "ATTACK", 49, 38) })
check("stranded builder: melee departure stays held", ops(73), "")
applyOrders(player, PID, 15, { row(72, "MOVE_TO", 49, 37), row(73, "MOVE_TO", 49, 36) })
check("stranded builder: no-op civilian move does not release guard", ops(73), "")
host.paths["72:" .. plotIndex(50, 36)] = { plots = { plotIndex(49, 37) }, turns = { 0 } }
applyOrders(player, PID, 15, { row(72, "MOVE_TO", 50, 36), row(73, "MOVE_TO", 49, 36) })
check("stranded builder: no-path civilian move does not release guard", ops(73), "")
-- In-place ranged fire is allowed to clear the threat.
applyOrders(player, PID, 15, { row(73, "RANGE_ATTACK", 49, 38) })
check("stranded builder: in-place fire remains available", ops(73), "UNITOPERATION_RANGE_ATTACK@49,38")
host.ops = {}
host.barbarians = {}
applyOrders(player, PID, 16, { row(73, "MOVE_TO", 49, 36) })
check("stranded builder: guard released when danger clears", ops(73), "UNITOPERATION_MOVE_TO@49,36")

-- A safe civilian escape must leave the guard's independent order intact.
reset()
host.units[74] = { id = 74, kind = "UNIT_BUILDER", x = 1, y = 2, moves = 2 }
host.units[75] = { id = 75, kind = "UNIT_WARRIOR", x = 1, y = 2, moves = 2 }
host.barbarians[112] = { id = 112, kind = "UNIT_SLINGER", x = 1, y = 4, moves = 0 }
host.paths["74:" .. plotIndex(1, 1)] = {
	plots = { plotIndex(1, 2), plotIndex(1, 1) }, turns = { 0, 1 } }
applyOrders(player, PID, 7, { row(74, "MOVE_TO", 1, 3), row(75, "MOVE_TO", 2, 1) })
check("builder safely escapes: escape still executes", ops(74), "UNITOPERATION_MOVE_TO@1,1")
check("builder safely escapes: guard released", ops(75), "UNITOPERATION_MOVE_TO@2,1")

-- A safe city origin does not justify reserving its garrison just because a
-- Builder's outbound job was refused.
reset()
host.cities[1] = { x = 1, y = 1 }
host.units[76] = { id = 76, kind = "UNIT_BUILDER", x = 1, y = 1, moves = 2 }
host.units[77] = { id = 77, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.barbarians[113] = { id = 113, kind = "UNIT_SLINGER", x = 1, y = 3, moves = 0 }
applyOrders(player, PID, 7, { row(76, "MOVE_TO", 1, 2), row(77, "MOVE_TO", 2, 1) })
check("city builder: refused job does not freeze garrison", ops(77), "UNITOPERATION_MOVE_TO@2,1")

-- Gathering Storm's forest-fire table kills civilians during the active
-- FEATURE_BURNING_* phase, even when a combat escort is present.  A burnt
-- feature is the safe post-fire state, and combat units are not covered by
-- this civilian floor.
reset()
host.units[68] = { id = 68, kind = "UNIT_BUILDER", x = 1, y = 1, moves = 2 }
host.units[69] = { id = 69, kind = "UNIT_SETTLER", x = 3, y = 1, moves = 2 }
host.units[70] = { id = 70, kind = "UNIT_WARRIOR", x = 5, y = 1, moves = 2 }
host.units[71] = { id = 71, kind = "UNIT_BUILDER", x = 7, y = 1, moves = 2 }
for _, item in ipairs({
	{ id = 68, fromX = 1, x = 1, y = 2, feature = 1 },
	{ id = 69, fromX = 3, x = 3, y = 2, feature = 2 },
	{ id = 70, fromX = 5, x = 5, y = 2, feature = 1 },
	{ id = 71, fromX = 7, x = 7, y = 2, feature = 3 },
}) do
	host.paths[item.id .. ":" .. plotIndex(item.x, item.y)] = {
		plots = { plotIndex(item.fromX, 1),
			plotIndex(item.x, item.y) }, turns = { 0, 1 } }
	featurePlots[plotIndex(item.x, item.y)] = item.feature
end
applyOrders(player, PID, 7, {
	row(68, "MOVE_TO", 1, 2), row(69, "MOVE_TO", 3, 2),
	row(70, "MOVE_TO", 5, 2), row(71, "MOVE_TO", 7, 2),
})
check("active fire: builder stays off burning forest", ops(68), "")
check("active fire: settler stays off burning jungle", ops(69), "")
check("active fire: combat unit still moves", ops(70), "UNITOPERATION_MOVE_TO@5,2")
check("active fire: burnt forest remains legal", ops(71), "UNITOPERATION_MOVE_TO@7,2")
check("active fire: both civilians are counted", board.stats.active_fire_civilian_held, 2)
check("active fire: refusal is named", has(lastEvent("orders"), '"active_fire_civilian_hold":2'), true)
check("active fire: event names feature", has(lastEvent("active_fire_civilian_hold"), '"feature":"FEATURE_'), true)

-- Stalled movement reports the host path endpoint and activity before fallback.
reset()
host.units[80] = { id = 80, kind = "UNIT_GALLEY", x = 1, y = 1, moves = 3 }
local stalled = unitObject(host.units[80])
local oldActivity = UnitManager.GetActivityType
UnitManager.GetActivityType = function() return 12345 end
host.paths["80:" .. plotIndex(4, 1)] = {
	plots = { plotIndex(1, 1), plotIndex(3, 1) }, turns = { 0, 1 } }
board.moveAttempts[80] = { turn = 7, moves = 3, fallback = true }
local entry = { expect = { x = 4, y = 1 }, wait = 30 }
check("noop evidence preserves exhausted fallback", board.moveNoop(player, PID, 80,
	stalled, entry, 7, 1, 1, 3), false)
local diagnostic = lastEvent("move_noop")
check("noop evidence includes native activity", has(diagnostic, '"activity":12345'), true)
check("noop evidence names an unlisted activity by its value", has(diagnostic, '"activity_name":"12345"'), true)
local oldActivityTypes = rawget(_G, "ActivityTypes")
ActivityTypes = { ACTIVITY_OPERATION = 12345, ACTIVITY_AWAKE = 777 }
check("noop evidence names a stock activity", board.noopEvidence(stalled, 4, 1).activity_name, "operation")
check("the namer reads the stock enum", board.activityName(777), "awake")
check("no activity is no name", board.activityName(nil), nil)
ActivityTypes = oldActivityTypes
check("noop evidence includes partial endpoint", has(diagnostic, '"path_last":103'), true)
check("noop evidence identifies incomplete path", has(diagnostic, '"path_reaches_destination":false'), true)
check("noop evidence includes turn and length", has(diagnostic, '"path_last_turn":1')
	and has(diagnostic, '"path_count":2'), true)
check("noop evidence issues no orders", #host.ops, 0)
host.paths["80:" .. plotIndex(4, 1)].plots[2] = plotIndex(4, 1)
check("noop evidence confirms complete path", board.noopEvidence(stalled, 4, 1).path_reaches_destination, true)
local oldPath = UnitManager.GetMoveToPathEx
UnitManager.GetActivityType = function() error("unavailable") end
UnitManager.GetMoveToPathEx = function() error("unavailable") end
local unavailable = board.noopEvidence(stalled, 4, 1)
check("noop evidence unavailable activity stays unknown", unavailable.activity, nil)
check("noop evidence unavailable path stays unknown", unavailable.path_count, nil)
UnitManager.GetMoveToPathEx = function() return { plots = {} } end
check("noop evidence empty path is observed", board.noopEvidence(stalled, 4, 1).path_count, 0)
check("noop evidence empty path has unknown endpoint", board.noopEvidence(stalled, 4, 1).path_reaches_destination, nil)
UnitManager.GetMoveToPathEx, UnitManager.GetActivityType = oldPath, oldActivity

if failures > 0 then
	print(string.format("\n%d check(s) failed", failures))
	os.exit(1)
end
print("\nall host-board checks passed")
