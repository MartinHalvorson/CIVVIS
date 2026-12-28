-- Offline regression for Great Person movement targets.
--
-- `GetActivationHighlightPlots` is the host's activation-eligibility list. It
-- is not a movement path, and Civ6 can accept MOVE_TO for a highlighted plot
-- that is behind a closed border without moving the unit. The driver must
-- skip that plot when the host pathfinder explicitly says it is unreachable.
--
-- Run: lua5.1 tools/civ6_control/mod/great_person_path_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end

local EXPORTS = {
	CivvisApplyOrders = true, CivvisResolveActions = true, CivvisExportState = true,
	CivvisFrames = true,
}
local LOG = {}
Automation = { Log = function(line) LOG[#LOG + 1] = line end }
UnitOperationTypes = { PARAM_X = "x", PARAM_Y = "y" }
UnitCommandTypes = {}

local function plotIndex(x, y)
	return y * 100 + x
end

local function emptyIterator()
	return function() return nil end
end

local function plot(x, y)
	return {
		GetX = function() return x end,
		GetY = function() return y end,
	}
end

local plots = {
	[plotIndex(2, 1)] = plot(2, 1), -- nearest highlight, but unreachable
	[plotIndex(4, 1)] = plot(4, 1), -- farther highlight, reachable
}
Map = {
	GetPlotDistance = function(x1, y1, x2, y2)
		return math.max(math.abs(x1 - x2), math.abs(y1 - y2))
	end,
	GetPlot = function() return nil end,
	GetPlotIndex = plotIndex,
	GetPlotByIndex = function(index) return plots[index] end,
}

local GP_INDIVIDUAL = 1001
local GP_CLASS = 2001
local function emptyTable()
	return setmetatable({}, {
		__index = function() return nil end,
		__call = function() return emptyIterator() end,
	})
end
GameInfo = setmetatable({
	GreatPersonIndividuals = {
		[GP_INDIVIDUAL] = {
			GreatPersonIndividualType = "GREAT_PERSON_INDIVIDUAL_CHARLES_DARWIN",
		},
	},
	GreatPersonClasses = {
		[GP_CLASS] = {
			GreatPersonClassType = "GREAT_PERSON_CLASS_SCIENTIST",
		},
	},
	GreatWorks = emptyIterator,
	GreatWork_ValidSubTypes = emptyIterator,
	DistrictReplaces = emptyIterator,
	Buildings = emptyIterator,
	Units = {
		UNIT_GREAT_SCIENTIST = {
			UnitType = "UNIT_GREAT_SCIENTIST", Combat = 0, RangedCombat = 0,
		},
	},
}, { __index = function(_, key)
	if key == "UnitOperations" or key == "UnitCommands" then
		return setmetatable({}, {
			__index = function(_, name) return { Hash = name } end,
		})
	end
	return emptyTable()
end })

rawset(_G, "CivvisControlConfig", {
	GreatPeopleUse = true,
	ExploreUnassigned = false,
	OrderQueue = false,
})
setmetatable(_G, { __index = function(_, key)
	if EXPORTS[key] then return rawget(_G, key) end
	return stub()
end })

local host = { units = {}, ops = {}, paths = {}, cities = {}, commands = {} }
local PID = 0
local function greatPerson(individual)
	return {
		IsGreatPerson = function() return true end,
		GetIndividual = function() return individual or host.individual or GP_INDIVIDUAL end,
		GetClass = function() return GP_CLASS end,
		GetActionCharges = function() return host.charges or 1 end,
		GetActivationHighlightPlots = function()
			return host.highlights or { plotIndex(2, 1), plotIndex(4, 1) }
		end,
	}
end
local function unitObject(u)
	return {
		GetID = function() return u.id end,
		GetX = function() return u.x end,
		GetY = function() return u.y end,
		GetMovesRemaining = function() return u.moves or 2 end,
		GetMaxMoves = function() return 2 end,
		GetUnitType = function() return u.kind end,
		GetType = function() return u.kind end,
		GetDamage = function() return 0 end,
		GetGreatPerson = function() return u.gp end,
		GetFortifyTurns = function() return 0 end,
		GetFormationUnitCount = function() return u.formationCount or 1 end,
		GetBuildCharges = function() return 0 end,
		GetSpreadCharges = function() return 0 end,
		GetReligionType = function() return -1 end,
		GetAttacksRemaining = function() return 1 end,
		GetRange = function() return 0 end,
		GetReligiousStrength = function() return 0 end,
	}
end

UnitManager = {
	GetQueuedDestination = function() return nil end,
	GetActivityType = function() return nil end,
	GetUnit = function(_, id)
		local u = host.units[id]
		return u ~= nil and unitObject(u) or nil
	end,
	CanStartOperation = function() return true end,
	RequestOperation = function(unit, operation, params)
		local u = host.units[unit:GetID()]
		host.ops[#host.ops + 1] = {
			id = u.id, operation = operation,
			x = params and params.x, y = params and params.y,
		}
	end,
	CanStartCommand = function(_, command)
		return host.canActivate and command == "UNITCOMMAND_ACTIVATE_GREAT_PERSON"
	end,
	RequestCommand = function(_, command) host.commands[#host.commands + 1] = command end,
}
local pathFinder = function(unit, destination)
	return host.paths[unit:GetID() .. ":" .. destination]
end
UnitManager.GetMoveToPathEx = pathFinder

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
		local units = {}
		for _, u in pairs(host.units) do units[#units + 1] = unitObject(u) end
		table.sort(units, function(a, b) return a:GetID() < b:GetID() end)
		return { Members = members(units) }
	end,
	GetID = function() return PID end,
	GetStats = function() return { GetNumProjectsAdvanced = function() return host.launched and 1 or 0 end } end,
	GetCities = function() return { Members = members(host.cities) } end,
	GetDiplomacy = function() return { IsAtWarWith = function() return false end } end,
	GetScore = function() return 0 end,
	GetTreasury = function()
		return { GetGoldBalance = function() return 0 end }
	end,
	GetTechs = function() return nil end,
	GetCulture = function() return nil end,
	GetReligion = function() return nil end,
	GetGovernors = function() return nil end,
	GetTrade = function() return nil end,
	GetInfluence = function() return nil end,
	GetResources = function() return nil end,
	GetEra = function() return 0 end,
	IsTurnActive = function() return true end,
}, { __index = function() return stub() end })
Players = setmetatable({}, { __index = function(_, pid)
	if pid == PID then return player end
	return setmetatable({
		IsBarbarian = function() return true end,
		GetUnits = function() return { Members = members({}) } end,
		GetCities = function() return { Members = members({}) } end,
	}, { __index = function() return stub() end })
end })
PlayerManager = {
	GetAliveIDs = function() return { PID, 63 } end,
	GetAliveMajorIDs = function() return { PID } end,
	GetAliveMinors = function() return {} end,
}
PlayersVisibility = setmetatable({}, { __index = function()
	return { IsVisible = function() return true end, IsRevealed = function() return true end }
end })
Game = {
	GetLocalPlayer = function() return PID end,
	GetCurrentGameTurn = function() return 7 end,
}

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtime_err = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtime_err))
local applyOrders = rawget(_G, "CivvisApplyOrders")
local resolveActions = rawget(_G, "CivvisResolveActions")
local exportState = rawget(_G, "CivvisExportState")
assert(type(applyOrders) == "function", "CivvisApplyOrders is not exported")
assert(type(resolveActions) == "function", "CivvisResolveActions is not exported")
assert(type(exportState) == "function", "CivvisExportState is not exported")
resolveActions()

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", name, tostring(got)))
	end
end
local function lastEvent(kind)
	for i = #LOG, 1, -1 do
		if LOG[i]:find('"kind":"' .. kind .. '"', 1, true) then
			return LOG[i]
		end
	end
	return nil
end
local function reset(id)
	host.units, host.ops, host.paths, host.commands = {}, {}, {}, {}
	host.cities, host.individual, host.charges, host.canActivate, host.launched = {}, nil, nil, false, false
	host.units[id] = {
		id = id, kind = "UNIT_GREAT_SCIENTIST", x = 1, y = 1,
		gp = greatPerson(),
	}
	end

-- The nearest highlighted plot has no host route. The driver must choose the
-- farther plot whose path terminates at the requested destination.
reset(10)
local origin = plotIndex(1, 1)
local reachable = plotIndex(4, 1)
host.paths["10:" .. reachable] = { plots = { origin, reachable }, turns = { 0, 1 } }
applyOrders(player, PID, 7, {})
check("unreachable nearest highlight is skipped", host.ops[1] ~= nil and host.ops[1].x, 4)
check("reachable activation plot is selected", host.ops[1] ~= nil and host.ops[1].y, 1)
check("move telemetry names the reachable plot",
	(lastEvent("gp") or ""):find('"action":"moving"', 1, true) ~= nil
		and (lastEvent("gp") or ""):find('"x":4', 1, true) ~= nil, true)

-- A path that exists but terminates short of the requested highlight is not a
-- route to that activation plot either, so it must not be handed to the host.
reset(11)
host.paths["11:" .. plotIndex(2, 1)] = { plots = { origin }, turns = { 0 } }
host.paths["11:" .. reachable] = { plots = { origin }, turns = { 0 } }
applyOrders(player, PID, 7, {})
check("partial path is rejected", #host.ops, 0)
check("unreachable highlights become idle",
	(lastEvent("gp") or ""):find('"action":"idle"', 1, true) ~= nil, true)

-- If an older host does not expose the pathfinder, retain the prior
-- highlight-based behavior rather than treating an unknown API as a hard no.
reset(12)
UnitManager.GetMoveToPathEx = nil
applyOrders(player, PID, 7, {})
check("missing path API keeps compatibility", host.ops[1] ~= nil and host.ops[1].x, 2)
UnitManager.GetMoveToPathEx = pathFinder

-- The Admiral in single-20261225T012721Z-p2 on t73 had an activation
-- highlight in another city and no sailing route. The transfer menu and
-- the final operation check are independent of that highlight.
do
	local oldTargets, oldCan, oldMap = UnitManager.GetOperationTargets, UnitManager.CanStartOperation, Map.GetPlot
	local oldResults = rawget(_G, "UnitOperationResults")
	UnitOperationResults = { PLOTS = "plots" }
	local op = "UNITOPERATION_TELEPORT_TO_CITY"
	local to = plotIndex(2, 1)
	local oldClass, oldPerson = GameInfo.GreatPersonClasses[GP_CLASS], GameInfo.GreatPersonIndividuals[GP_INDIVIDUAL]
	GameInfo.GreatPersonClasses[GP_CLASS] = { GreatPersonClassType = "GREAT_PERSON_CLASS_ADMIRAL" }
	GameInfo.GreatPersonIndividuals[GP_INDIVIDUAL] = { GreatPersonIndividualType = "GREAT_PERSON_INDIVIDUAL_HIMERIOS" }
	GameInfo.Units.UNIT_GREAT_ADMIRAL = { UnitType = "UNIT_GREAT_ADMIRAL", Combat = 0, RangedCombat = 0 }
	local owner, menu, permit, checked
	Map.GetPlot = function(x, y)
		return { GetOwner = function() return owner end }
	end
	UnitManager.GetOperationTargets = function(unit, operation)
		if operation == op then
			if menu == false then error("menu unavailable") end
			return menu
		end
	end
	UnitManager.CanStartOperation = function(...)
		local unit, operation, target, params = ...
		if operation ~= op then return true end
		checked = select("#", ...) == 4 and target == nil and unit:GetID() == 81
			and params and params.x == 2 and params.y == 1
		return permit and checked
	end
	local function test(case)
		reset(81)
		LOG = {}
		local u = host.units[81]
		u.kind = "UNIT_GREAT_ADMIRAL"
		host.highlights = { to }
		host.paths["81:" .. to] = { plots = {origin}, turns = {0} }
		owner, menu, permit, checked = PID, {plots = {to}}, true, false
		if case == "no menu" then menu = nil
		elseif case == "broken menu" then menu = false
		elseif case == "other city" then menu = {plots = {reachable}}
		elseif case == "refused" then permit = false
		elseif case == "rival city" then owner = 1
		elseif case == "not highlighted" then host.highlights = {}
		elseif case == "linked" then u.formationCount = 2
		elseif case == "spent" then u.moves = 0
		elseif case == "no charges" then host.charges = 0
		elseif case == "not a Great Person" then u.gp = nil
		elseif case == "sailing" then host.paths["81:" .. to] = {plots = {origin,to}, turns = {0,1}}
		elseif case == "other reachable highlight" then
			host.highlights[2] = reachable
			host.paths["81:" .. reachable] = {plots = {origin,reachable}, turns = {0,1}}
		end
		applyOrders(player, PID, 7, {{kind = "unit", subject = 81, verb = "MOVE_TO", x = 2, y = 1}})
	end
	test("allowed")
	check("the exact native transfer was checked", checked, true)
	check("one transfer goes out", #host.ops, 1)
	check("the Admiral takes a transfer", host.ops[1] and host.ops[1].operation, op)
	check("the request has its own receipt", lastEvent("gp_transfer_requested") ~= nil, true)
	check("the walk is not also refused", lastEvent("order_refused"), nil)
	test("other reachable highlight")
	check("the automatic driver leaves the transfer alone", #host.ops, 1)
	check("the requested city beats a new walk", host.ops[1] and host.ops[1].x, 2)
	for _, case in ipairs({"no menu", "other city", "refused", "rival city", "not highlighted",
			"linked", "not a Great Person", "broken menu", "spent", "no charges"}) do
		test(case)
		check("no transfer with " .. case, #host.ops, 0)
		check("original refusal with " .. case,
			(lastEvent("order_refused") or ""):find('"move_no_path"', 1, true) ~= nil, true)
	end
	test("sailing")
	check("the host's normal route still wins", host.ops[1] and host.ops[1].operation, "UNITOPERATION_MOVE_TO")
	check("no transfer with a sailing route", checked, false)
	host.highlights = nil
	GameInfo.GreatPersonClasses[GP_CLASS], GameInfo.GreatPersonIndividuals[GP_INDIVIDUAL] = oldClass, oldPerson
	GameInfo.Units.UNIT_GREAT_ADMIRAL = nil
	UnitManager.GetOperationTargets, UnitManager.CanStartOperation, Map.GetPlot = oldTargets, oldCan, oldMap
	rawset(_G, "UnitOperationResults", oldResults)
end

-- A Great General may be used on nearly every plot of the map, and each path asked of
-- the host takes milliseconds: the nearest is asked for first, and no more after the
-- first that can be reached. The answer is the one a search of them all gives.
do
	local asked = 0
	local function everywhere(id, near)
		reset(id)
		host.highlights = {}
		for y = 60, 1, -1 do
			for x = 1, 50 do
				local to = plotIndex(x, y)
				plots[to] = plots[to] or plot(x, y)
				host.highlights[#host.highlights + 1] = to
				if math.max(math.abs(x - 1), math.abs(y - 1)) >= near then
					host.paths[id .. ":" .. to] = { plots = { origin, to }, turns = { 0, 1 } }
				end
			end
		end
		asked = 0
		UnitManager.GetMoveToPathEx = function(unit, to) asked = asked + 1; return pathFinder(unit, to) end
		applyOrders(player, PID, 7, {})
		UnitManager.GetMoveToPathEx = pathFinder
	end
	everywhere(13, 3)
	check("the nearest reachable plot, the host's first of those as near",
		host.ops[1] and (host.ops[1].x .. "," .. host.ops[1].y), "1,4")
	check("the eight nearer and itself are asked first", asked, 10)
	everywhere(14, 40)
	check("sixty out of reach are enough", asked, 60)
	check("and it waits", #host.ops, 0)
	host.highlights = nil
end

-- Exercise the actual order driver, including activation before movement.
-- Standard-speed costs from Projects.xml:29-33 and Expansion2_Projects.xml:32-35;
-- the city queue below prices them at Online speed (half), as the host does.
local projects = {}
for index, entry in ipairs({
	{ "PROJECT_LAUNCH_EARTH_SATELLITE", 900 }, { "PROJECT_LAUNCH_MOON_LANDING", 1500 },
	{ "PROJECT_LAUNCH_MARS_BASE", 1800 }, { "PROJECT_LAUNCH_EXOPLANET_EXPEDITION", 2100 },
	{ "PROJECT_ORBITAL_LASER", 600 }, { "PROJECT_TERRESTRIAL_LASER", 600 },
	{ "PROJECT_LAUNCH_MARS_REACTOR", 1800 } }) do
	projects[index] = { Index = index, Hash = index, ProjectType = entry[1], Cost = entry[2] }
	projects[entry[1]] = projects[index]
end
GameInfo.Projects = projects
local SPACEPORT = { Index = 77, DistrictType = "DISTRICT_SPACEPORT" }
GameInfo.Districts = setmetatable({ [77] = SPACEPORT, DISTRICT_SPACEPORT = SPACEPORT },
	{ __call = function() return function() return nil end end })
GameInfo.GreatPersonIndividuals[1002] = { GreatPersonIndividualType = "GREAT_PERSON_INDIVIDUAL_CARL_SAGAN" }
GameInfo.GreatPersonIndividuals[1003] = { GreatPersonIndividualType = "GREAT_PERSON_INDIVIDUAL_SERGEI_KOROLEV" }
GameInfo.GreatPersonIndividuals[1004] = { GreatPersonIndividualType = "GREAT_PERSON_INDIVIDUAL_STEPHANIE_KWOLEK" }
Map.GetPlot = function(x, y) return { x = x, y = y } end
Cities = { GetPlotPurchaseCity = function(p) return host.cityAt and host.cityAt[p.x] end }
local function pad(x, y)
	return {
		GetType = function() return SPACEPORT.Index end,
		GetX = function() return x end, GetY = function() return y end,
		IsComplete = function() return true end,
		IsPillaged = function() return false end,
	}
end
-- One of our cities. `opts.progress` is the host's progress on the current
-- project; its cost is the Online price unless `opts.cost` names one.
local function spaceCity(id, project, opts)
	opts = opts or {}
	return {
		GetID = function() return id end, GetOwner = function() return PID end,
		GetBuildQueue = function() return {
			GetCurrentProductionTypeHash = function() return project end,
			GetProductionYield = function() return opts.production or 20 end,
			GetTurnsLeft = function() return opts.turns or 10 end,
			GetProjectProgress = function() return opts.progress or 0 end,
			GetProjectCost = function(_, index)
				return opts.cost or (projects[index] and projects[index].Cost / 2) or -1
			end,
		} end,
		GetYield = function() return opts.production or 20 end,
		GetDistricts = function() return { Members = members(opts.pads or {}) } end,
	}
end
local function spaceCase(id, project, charges, turns, progress)
	reset(id)
	host.individual, host.charges, host.canActivate = 1002, charges, true
	local city = spaceCity(id, project, { turns = turns, progress = progress })
	host.cities, host.cityAt = { city }, { [1] = city, [2] = city, [4] = city }
end
-- The launches are serial, so a fresh link of any stage takes the charge
-- (old policy: reserved for Exoplanet, 6 of 12 live people never used).
for _, project in ipairs({1, 2, 3}) do
	spaceCase(20 + project, project, 1)
	applyOrders(player, PID, 7, {})
	check("fresh launch link takes the charge at stage " .. project, #host.commands, 1)
	check("activation reported at stage " .. project,
		(lastEvent("gp") or ""):find('"action":"activated"', 1, true) ~= nil, true)
end
spaceCase(30, 3, 2)
host.individual = 1003
applyOrders(player, PID, 7, {})
check("Korolev accelerates Mars", #host.commands, 1)
spaceCase(31, 4, 1)
applyOrders(player, PID, 7, {})
check("last charge launches Exoplanet", #host.commands, 1)
applyOrders(player, PID, 7, {})
check("asynchronous activation cannot spend twice on one city", #host.commands, 1)
spaceCase(32, 4, 1, 1)
applyOrders(player, PID, 7, {})
check("one-turn project does not consume boost", #host.commands, 0)
spaceCase(33, 5, 1)
applyOrders(player, PID, 7, {})
check("leftover grant accelerates a laser", #host.commands, 1)
spaceCase(34, 1, 1)
host.individual = 1004
applyOrders(player, PID, 7, {})
check("permanent Kwolek bonus activates early", #host.commands, 1)
spaceCase(35, 7, 1)
projects.PROJECT_LAUNCH_EXOPLANET_EXPEDITION = nil
applyOrders(player, PID, 7, {})
check("vanilla charge can finish Mars", #host.commands, 1)
projects.PROJECT_LAUNCH_EXOPLANET_EXPEDITION = projects[4]
spaceCase(36, 4, 1)
host.canActivate = false
host.cityAt[1], host.cityAt[2] = nil, nil
host.paths["36:" .. reachable] = { plots = { origin, reachable }, turns = { 0, 1 } }
applyOrders(player, PID, 7, {})
check("walk to the spending city instead of nearest highlight", host.ops[1] and host.ops[1].x, 4)
spaceCase(37, 4, 1)
host.cityAt = {}
applyOrders(player, PID, 7, {})
check("unknown city cannot consume finite grant", #host.commands, 0)

-- Hold only when the next link would take at least twice what this one still
-- can. Live 204504Z: Sagan born beside a Mars Base 709/900 done (4 turns to
-- save) spent on the Exoplanet four turns later (10 turns).
spaceCase(50, 3, 1, 3, 709)
applyOrders(player, PID, 7, {})
check("nearly built Mars waits for the Exoplanet", #host.commands, 0)
check("the wait is reported", (lastEvent("gp") or ""):find('"action":"reserved_space_boost"', 1, true) ~= nil, true)
spaceCase(51, 3, 1, 3, 709)
host.individual = 1003
applyOrders(player, PID, 7, {})
check("nearly built Mars waits for Korolev too", #host.commands, 0)
-- Live 211309Z: Korolev passed a Moon 158/750 with 12 turns left at t178 and
-- was spent on the t196 Exoplanet (about 4 turns).
spaceCase(52, 2, 1, 12, 158)
host.individual = 1003
applyOrders(player, PID, 7, {})
check("a part-built Moon with most of its build left takes Korolev", #host.commands, 1)
spaceCase(53, 1, 1, 3, 300)
host.individual = 1003
applyOrders(player, PID, 7, {})
check("a Satellite two-thirds built waits for the Moon", #host.commands, 0)

spaceCase(38, 1, 1)
applyOrders(player, PID, 7, { { kind = "unit", subject = 38, verb = "ACTIVATE_GREAT_PERSON" } })
check("explicit order spends on the first link", #host.commands, 1)
local civvisActivation = nil
for _, line in ipairs(LOG) do
	if line:find('"action":"activated_by_civvis"', 1, true) and line:find('"unit":38', 1, true) then
		civvisActivation = line
	end
end
check("CIVVIS's activation is reported as a gp event", civvisActivation ~= nil, true)
check("the report names the individual", civvisActivation ~= nil
	and civvisActivation:find("GREAT_PERSON_INDIVIDUAL_CARL_SAGAN", 1, true) ~= nil, true)
spaceCase(54, 3, 1, 3, 709)
applyOrders(player, PID, 7, { { kind = "unit", subject = 54, verb = "ACTIVATE_GREAT_PERSON" } })
check("explicit order still reserves a nearly built link", #host.commands, 0)
spaceCase(39, 4, 1)
applyOrders(player, PID, 7, { { kind = "unit", subject = 39, verb = "ACTIVATE_GREAT_PERSON" } })
check("explicit Exoplanet activation order consumes charge once", #host.commands, 1)
spaceCase(40, 1, 1)
local policy = CivvisSpaceBoost.forUnit(player, unitObject(host.units[40]), 7)
check("bridge exports first-link movement targets", #CivvisSpaceBoost.filterPlots(player, policy,
	{ { x = 2, y = 1 }, { x = 4, y = 1 } }), 2)
spaceCase(41, 4, 1)
host.cityAt[2] = nil
policy = CivvisSpaceBoost.forUnit(player, unitObject(host.units[41]), 7)
local filtered = CivvisSpaceBoost.filterPlots(player, policy, { { x = 2, y = 1 }, { x = 4, y = 1 } })
check("bridge exports eligible target only", #filtered, 1)
check("bridge exports correct city", filtered[1] and filtered[1].x, 4)

-- ★ Waiting happens on a Spaceport, not at the birthplace. No city is
-- launching anything, so the person walks to the pad and holds there.
local function stageCase(id, cities)
	reset(id)
	host.individual, host.charges, host.canActivate = 1002, 1, false
	host.cities, host.cityAt = cities, {}
end
local padA, padB = plotIndex(6, 1), plotIndex(8, 1)
stageCase(60, { spaceCity(60, nil, { pads = { pad(6, 1) } }) })
host.paths["60:" .. padA] = { plots = { origin, plotIndex(5, 1), padA }, turns = { 0, 1, 1 } }
applyOrders(player, PID, 7, {})
check("held space person walks to the Spaceport", host.ops[1] and host.ops[1].x, 6)
check("the walk is reported once", (lastEvent("gp") or ""):find('"action":"moving_to_spaceport"', 1, true) ~= nil, true)
check("no charge spent while nothing launches", #host.commands, 0)
local stagePlots = CivvisSpaceBoost.stagePlots(player, unitObject(host.units[60]))
check("export names the pad for civvis_orders", stagePlots[1] and stagePlots[1].x, 6)
check("export pad distance", stagePlots[1] and stagePlots[1].distance, 5)

stageCase(61, { spaceCity(61, nil, { pads = { pad(6, 1) } }) })
host.units[61].x = 6
applyOrders(player, PID, 7, {})
check("a person on the pad stays", #host.ops, 0)
check("arrival is reported on the pad",
	(lastEvent("gp") or ""):find('"on_spaceport":true', 1, true) ~= nil, true)
check("stage plot at distance 0 is civvis_orders' hold",
	CivvisSpaceBoost.stagePlots(player, unitObject(host.units[61]))[1].distance, 0)

stageCase(62, { spaceCity(62, nil, { pads = { pad(6, 1) } }) })
applyOrders(player, PID, 7, {})
check("an unreachable pad is not walked to", #host.ops, 0)

-- The city running a launch outranks a richer one; a pad a sibling holds is
-- skipped (one civilian per plot).
local launching = spaceCity(63, 1, { progress = 400, production = 10, pads = { pad(6, 1) } })
local richer = spaceCity(64, nil, { production = 50, pads = { pad(8, 1) } })
stageCase(63, { launching, richer })
host.paths["63:" .. padA] = { plots = { origin, padA }, turns = { 0, 1 } }
host.paths["63:" .. padB] = { plots = { origin, padB }, turns = { 0, 2 } }
applyOrders(player, PID, 7, {})
check("the launching city's pad outranks more production", host.ops[1] and host.ops[1].x, 6)
stageCase(63, { launching, richer })
host.paths["63:" .. padA] = { plots = { origin, padA }, turns = { 0, 1 } }
host.paths["63:" .. padB] = { plots = { origin, padB }, turns = { 0, 2 } }
host.units[65] = { id = 65, kind = "UNIT_GREAT_ENGINEER", x = 6, y = 1, gp = greatPerson(1003) }
applyOrders(player, PID, 7, {})
local sagan = nil
for _, op in ipairs(host.ops) do if op.id == 63 then sagan = op end end
check("a pad a sibling holds is skipped", sagan and sagan.x, 8)

-- A forwarded command may leave its unit visible until the next frame.
-- Keeping that unit on the board must not cause a second activation.
reset(70)
host.canActivate = true
applyOrders(player, PID, 7, { { kind = "unit", subject = 70, verb = "ACTIVATE_GREAT_PERSON" } })
check("a direct activation spends once", #host.commands, 1)
check("a direct activation leaves its removal marker", CivvisLedger.expected_gp_activation["70"], 7)

-- The decision arrives before the camera is ready for its unit. The
-- fallback must leave its charges and project untouched for the queue.
do
	local now = 100
	UI = { GetElapsedTime = function() return now end }
	ExposedMembers = {}
	CivvisControlConfig.OrderQueue = true
	CivvisPace.on = true
	local function queuePerson(id)
		CivvisQueue.reset(7)
		CivvisPace.reset(-1)
		LOG = {}
		applyOrders(player, PID, 7, { { kind = "unit", subject = id, verb = "ACTIVATE_GREAT_PERSON" } })
		check("activation waits for the watch", CivvisQueue.pendingCount(), 1)
		check("the fallback spends no charge ahead of the camera", #host.commands, 0)
		check("no early activation report", lastEvent("gp") == nil, true)
	end
	local function drain()
		for _ = 1, 6 do
			now = now + 2
			CivvisQueue.drain(player, PID, 7)
		end
		check("the activation queue drains", CivvisQueue.pendingCount(), 0)
	end
	spaceCase(71, 1, 2)
	queuePerson(71)
	drain()
	check("the queue alone spends the charge", #host.commands, 1)
	check("CIVVIS owns its queued activation",
		(lastEvent("gp") or ""):find('"action":"activated_by_civvis"', 1, true) ~= nil, true)
	check("no refused duplicate", CivvisQueue.stats.refused, 0)
	check("the queued activation can explain a removal", CivvisLedger.expected_gp_activation["71"], 7)
	reset(72)
	host.canActivate = true
	queuePerson(72)
	host.canActivate = false
	drain()
	check("a changed host gate is respected at dispatch", #host.commands, 0)
	check("a real refusal is still reported", CivvisQueue.stats.refused, 1)
	check("a refusal leaves no removal marker", CivvisLedger.expected_gp_activation["72"], nil)

	reset(73)
	host.canActivate = true
	applyOrders(player, PID, 7, {})
	check("an unmentioned person still uses the fallback", #host.commands, 1)

	reset(74)
	host.canActivate = true
	queuePerson(74)
	local request = UnitManager.RequestCommand
	UnitManager.RequestCommand = function(unit, command)
		request(unit, command)
		CivvisLedger.onUnitRemoved(PID, unit:GetID())
	end
	drain()
	UnitManager.RequestCommand = request
	check("a synchronous removal names the activation",
		(lastEvent("unit_lost") or ""):find('"cause":"great_person_activation"', 1, true) ~= nil, true)
	check("the removal consumes its marker", CivvisLedger.expected_gp_activation["74"], nil)

	-- A multi-charge Great Person remains on the map after its first activation
	-- request on turn 7. While the host is still draining that request on a
	-- later frame of turn 7, neither exportState nor the fallback driver may
	-- advertise or trigger a second activation or walk it off its tile.
	CivvisControlConfig.OrderQueue = false
	CivvisControlConfig.ExportState = true
	CivvisControlConfig.CivvisDecides = true
	CivvisPace.on = false
	local frames = rawget(_G, "CivvisFrames")
	reset(75)
	host.canActivate = true
	host.paths["75:" .. reachable] = { plots = { origin, reachable }, turns = { 0, 1 } }
	frames.current = 0
	applyOrders(player, PID, 7, { { kind = "unit", subject = 75, verb = "ACTIVATE_GREAT_PERSON" } })
	check("multi-charge activation fires once on frame 0", #host.commands, 1)
	LOG = {}
	exportState(player, PID, 7, 1)
	local sameTurnState = lastEvent("state") or ""
	check("same-turn replan exports can_activate false after activation request",
		sameTurnState:find('"can_activate":false', 1, true) ~= nil, true)
	frames.current = 1
	applyOrders(player, PID, 7, {})
	check("same-turn replan fallback does not send a second activation", #host.commands, 1)
	check("same-turn replan fallback does not walk the spent person away", #host.ops, 0)
	LOG = {}
	frames.current = 0
	exportState(player, PID, 8, 0)
	local nextTurnState = lastEvent("state") or ""
	check("next turn exports can_activate true again for remaining charges",
		nextTurnState:find('"can_activate":true', 1, true) ~= nil, true)
	applyOrders(player, PID, 8, {})
	check("next turn fallback can spend the remaining charge", #host.commands, 2)
end

if failures > 0 then
	print(string.format("%d failure(s)", failures))
	os.exit(1)
end
print("all checks passed")
