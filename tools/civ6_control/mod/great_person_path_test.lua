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

-- Seat 2 on turn 147 of a late game: the first step of a Great Person waited for the
-- unit ahead to leave its plot while this driver sent it all the way.
do
	local config, queue = CivvisControlConfig, CivvisQueue
	local wait, before, class = queue.moveDepartureWait, config.OrderQueue, GameInfo.GreatPersonClasses[GP_CLASS]
	config.OrderQueue = true
	queue.moveDepartureWait = function(_, _, row)
		if row.subject == 14 then return { x = row.x, y = row.y, peers = { 15 }, move = true } end
	end
	local function step()
		reset(14)
		host.units[15] = { id = 15, kind = "UNIT_GREAT_SCIENTIST", x = 2, y = 1 }
		host.paths["14:" .. reachable] = { plots = { origin, reachable }, turns = { 0, 1 } }
		applyOrders(player, PID, 7, { { kind = "unit", subject = 14, verb = "MOVE_TO", x = 2, y = 1 } })
	end
	step()
	check("the Great Person is sent all the way", host.ops[1] and host.ops[1].x, 4)
	check("its first step does not call it back", queue.pending[14], nil)
	check("and is refused by name", queue.stats.refusals.queue_great_person_walks, 1)
	-- A creator goes where the plan found a free slot, as when it has left already.
	GameInfo.GreatPersonClasses[GP_CLASS] = { GreatPersonClassType = "GREAT_PERSON_CLASS_WRITER" }
	step()
	check("a Great Writer waits for its own step", queue.pending[14] ~= nil, true)
	local sent = 0
	for _, op in ipairs(host.ops) do if op.id == 14 then sent = sent + 1 end end
	check("and is sent nowhere else", sent, 0)
	GameInfo.GreatPersonClasses[GP_CLASS] = class
	queue.moveDepartureWait, config.OrderQueue = wait, before
	queue.reset(7)
end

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

	-- Santa Cruz at Braga, civvis-t12-20261225T100353Z t144, frame 1.
	-- The Nau is on a highlight one tile off Porto. Only the host can
	-- tell us which cities are available for a transfer on this frame.
	local cfg = CivvisControlConfig
	local oldSolo, oldShare, oldUI = rawget(_G, "CivvisSolo"), rawget(_G, "ExposedMembers"), rawget(_G, "UI")
	local oldVisibility = PlayersVisibility
	local oldSeat, oldNamed, oldEmbedded = cfg.SoloSeat, cfg.SoloNamed, cfg.SoloEmbedded
	local start, ship, porto, second = plotIndex(51, 38), plotIndex(49, 29), plotIndex(50, 29), plotIndex(49, 30)
	local beforeAdjacent, beforeDistrict = Map.GetAdjacentPlot, GameInfo.Districts
	GameInfo.Districts = {}
	local function port(x, y)
		local p = plot(x, y)
		p.GetIndex = function() return plotIndex(x, y) end
		p.GetOwner = function() return owner end
		p.IsCity = function() return true end
		return p
	end
	plots[porto], plots[second] = port(50, 29), port(49, 30)
	GameInfo.Units.UNIT_CARAVEL = { UnitType = "UNIT_CARAVEL", Domain = "DOMAIN_SEA", Combat = 55 }
	GameInfo.Units.UNIT_PORTUGUESE_NAU = { UnitType = "UNIT_PORTUGUESE_NAU", Domain = "DOMAIN_SEA", Combat = 55 }
	GameInfo.Units.UNIT_MUSKETMAN = { UnitType = "UNIT_MUSKETMAN", Domain = "DOMAIN_LAND", Combat = 55 }
	GameInfo.Units.UNIT_TRADER = { UnitType = "UNIT_TRADER", Domain = "DOMAIN_SEA", Combat = 0 }
	GameInfo.GreatPersonIndividuals[GP_INDIVIDUAL] = { GreatPersonIndividualType = "GREAT_PERSON_INDIVIDUAL_SANTA_CRUZ" }
	local oldQueue = cfg.OrderQueue
	local function ffaSeat(case, when)
		local pending
		for i = 1, 100 do
			local name, value = debug.getupvalue(applyOrders, i)
			if name == "awaiting" then pending = value break end
		end
		assert(pending)
		local turn, source = pending.turn, pending.source
		local localPlayer, seat, watch = Game.GetLocalPlayer, CivvisSeat.seat, CivvisPace.on
		local solo, named, embedded = cfg.SoloSeat, cfg.SoloNamed, cfg.SoloEmbedded
		local elapsed, complete = UI.GetElapsedTime, UI.HasSentTurnComplete
		CivvisSeat.seat = case == "FFA other seat" and PID + 1 or PID
		cfg.SoloNamed, cfg.SoloEmbedded = false, false
		local hotseat, ffa, seats, human, decides = cfg.Hotseat, cfg.HotseatFreeForAll,
			cfg.HotseatSeats, cfg.HotseatHumanSeats, cfg.CivvisDecides
		cfg.SoloSeat, cfg.Hotseat, cfg.HotseatFreeForAll = false, true, case ~= "FFA off"
		cfg.HotseatSeats = case == "FFA observer" and { PID + 1 } or { PID }
		cfg.HotseatHumanSeats = case == "FFA human" and { PID } or {}
		cfg.CivvisDecides = case ~= "FFA fallback"
		Game.GetLocalPlayer = function() return case == "FFA handover" and PID + 1 or PID end
		UI.HasSentTurnComplete = function() return case == "FFA over" end
		pending.turn, pending.source = when, case == "FFA stale" and "civvis_stale" or "civvis"
		if case == "FFA prior turn" then pending.turn = when - 1 end
		return function()
			CivvisSeat.seat, CivvisPace.on, cfg.OrderQueue = seat, watch, oldQueue
			pending.turn, pending.source = turn, source
			Game.GetLocalPlayer = localPlayer
			UI.GetElapsedTime, UI.HasSentTurnComplete = elapsed, complete
			cfg.SoloSeat, cfg.SoloNamed, cfg.SoloEmbedded = solo, named, embedded
			cfg.Hotseat, cfg.HotseatFreeForAll, cfg.HotseatSeats = hotseat, ffa, seats
			cfg.HotseatHumanSeats, cfg.CivvisDecides = human, decides
		end
	end
	local function admiralOrders()
		local actions = {}
		for _, order in ipairs(host.ops) do if order.id == 81 then actions[#actions + 1] = order end end
		return actions
	end
	local function voyage(case, mode)
		cfg.OrderQueue = oldQueue
		reset(81)
		LOG = {}
		cfg.SoloSeat, cfg.SoloNamed, cfg.SoloEmbedded = case ~= "other mode", true, case ~= "app"
		CivvisSolo = { channel = { emit = function(_, _, line) LOG[#LOG + 1] = line end },
			seat = PID, person = function() return 1 end, open = function() return case ~= "closed" end }
		ExposedMembers = { CivvisSoloApp = {} }
		UI = { HasSentTurnComplete = function() return false end }
		PlayersVisibility = { [PID] = { IsVisible = function(_, x, y)
			return not (case == "fog" and x == 49 and y == 29 or case == "hidden city" and x == 50)
		end } }
		local u = host.units[81]
		u.kind, u.x, u.y = "UNIT_GREAT_ADMIRAL", 51, 38
		host.units[82] = { id = 82, kind = "UNIT_PORTUGUESE_NAU", x = 49, y = 29, moves = 0 }
		local row = { kind = "unit", subject = 81, verb = "MOVE_TO", x = 49, y = 29 }
		local rows = { row }
		host.highlights = { ship }
		host.paths["81:" .. ship] = { plots = {start}, turns = {0} }
		owner, menu, checked = PID, {plots = {porto}}, 0
		Map.GetPlot = function(x, y)
			if plotIndex(x, y) == ship then
				return { IsWater = function() return case ~= "land" end, GetOwner = function() return PID end }
			end
			return plots[plotIndex(x, y)]
		end
		UnitManager.CanStartOperation = function(...)
			local unit, operation, target, params = ...
			if operation ~= op then return true end
			checked = checked + 1
			return select("#", ...) == 4 and target == nil and unit:GetID() == 81
				and params and params.x == 50 and params.y == 29 and case ~= "refused"
		end
		local staging = case:match("^harbor") ~= nil
		local braga = plotIndex(52, 38)
		if staging then
			cfg.OrderQueue = case ~= "harbor queue off"
			CivvisQueue.reset(144)
			menu = {}
			plots[braga] = port(52, 38)
			plots[start] = plot(51, 38)
			plots[start].IsWater = function() return true end
			plots[start].GetOwner = function() return PID end
			plots[start].GetIndex = function() return start end
			plots[start].GetDistrictType = function() return 141 end
			local kind = case == "harbor commerce" and "DISTRICT_COMMERCIAL_HUB"
				or case == "harbor royal" and "DISTRICT_ROYAL_NAVY_DOCKYARD"
				or case == "harbor cothon" and "DISTRICT_COTHON" or "DISTRICT_HARBOR"
			GameInfo.Districts[141] = { DistrictType = kind }
			Map.GetAdjacentPlot = function(x, y, direction)
				if direction ~= 4 then return nil end
				if x == 51 and y == 38 and case ~= "harbor no home" then return plots[braga] end
				if x == 49 and y == 29 and case ~= "harbor no port" then return plots[porto] end
			end
			host.paths["81:" .. braga] = { plots = {start, braga}, turns = {0, 1} }
			if case == "harbor long route" then host.paths["81:" .. braga].turns[2] = 2
			elseif case == "harbor wrong route" then host.paths["81:" .. braga].plots[2] = second
			elseif case == "harbor no path" then host.paths["81:" .. braga] = nil
			elseif case == "harbor stays" then host.highlights[2] = start
			elseif case == "harbor ship leaving" then rows[2] = {kind = "unit", subject = 82, verb = "MOVE_TO", x = 48, y = 29}
			elseif case == "harbor no offer" then menu = {plots = {}}
			elseif case == "harbor unavailable" then menu = nil
			elseif case == "harbor error" then menu = false
			elseif case == "harbor other highlight" then
				host.highlights[2] = reachable
				host.paths["81:" .. reachable] = {plots = {start, reachable}, turns = {0, 3}}
			end
		end
		if case == "linked" then u.formationCount = 2
		elseif case == "not highlighted" then host.highlights = {}
		elseif case == "already there" then host.highlights[2] = start
		elseif case == "no ship" then host.units[82] = nil
		elseif case == "embarked" then host.units[82].kind = "UNIT_MUSKETMAN"
		elseif case == "civilian" then host.units[82].kind = "UNIT_TRADER"
		elseif case == "other person" then u.kind = "UNIT_GREAT_SCIENTIST"
		elseif case == "rival city" then owner = 1
		elseif case == "empty" then menu.plots = {}
		elseif case == "not adjacent" then menu.plots = {reachable}
		elseif case == "second port" then menu.plots = {second, porto}
		elseif case == "direct refused" then menu.plots = {ship, porto}
		elseif case == "nearby" then u.x, u.y = 48, 29
		elseif case == "sailing" then host.paths["81:" .. ship] = {plots = {start,ship}, turns = {0,1}}
		elseif case == "follow up" then rows[2] = {kind = "unit", subject = 81, verb = "ACTIVATE_GREAT_PERSON"}
		elseif case == "FORM_CORPS" or case == "FORM_ARMY" or case == "ENTER_FORMATION" then
			rows[2] = {kind = "unit", subject = 83, verb = case, x = PID, y = case == "ENTER_FORMATION" and 81 or 82}
		elseif case == "ship leaving" then rows[2] = {kind = "unit", subject = 82, verb = "MOVE_TO", x = 48, y = 29} end
		if case:match("^activate") then
			u.x, u.y = 49, 29
			host.units[82].moves, host.canActivate = 3, case ~= "activate unavailable"
			local activate = {kind = "unit", subject = 81, verb = "ACTIVATE_GREAT_PERSON"}
			local sail = {kind = "unit", subject = 82, verb = "MOVE_TO", x = 48, y = 29}
			rows = {sail, activate}
			if case == "activate first" then rows = {activate, sail}
			elseif case == "activate app" then cfg.SoloEmbedded = false
			elseif case == "activate other mode" then cfg.SoloSeat = false
			elseif case == "activate other class" then u.kind = "UNIT_GREAT_SCIENTIST"
			elseif case == "activate land unit" then host.units[82].kind = "UNIT_MUSKETMAN"
			elseif case == "activate cooldown" then host.charges = 0
			elseif case == "activate stale" then host.highlights = {}
			elseif case == "activate linked" then u.formationCount = 2
			elseif case == "activate follow up" then rows[3] = {kind = "unit", subject = 82, verb = "FORTIFY"}
			elseif case == "activate walk first" then table.insert(rows, 1, {kind = "unit", subject = 81, verb = "MOVE_TO", x = 50, y = 29})
			elseif case == "activate formation" then rows[3] = {kind = "unit", subject = 83, verb = "FORM_CORPS", x = PID, y = 82}
			elseif case == "activate attack" then sail.verb = "RANGE_ATTACK" end
			local beforeOp, beforeCommand = UnitManager.RequestOperation, UnitManager.RequestCommand
			local sent = {}
			UnitManager.RequestCommand = function(w, command)
				if w:GetID() == 81 and command == "UNITCOMMAND_ACTIVATE_GREAT_PERSON" then sent[#sent + 1] = "activate" end
				return beforeCommand(w, command)
			end
			UnitManager.RequestOperation = function(w, operation, params)
				if w:GetID() == 82 and operation == "UNITOPERATION_MOVE_TO" then sent[#sent + 1] = "sail" end
				return beforeOp(w, operation, params)
			end
			if case:match("^activate FFA") then
				-- Series 5 Game 4, Indonesia, turn 100. Santa Cruz could
				-- activate on the Caravel, which left before his command.
				local restore = ffaSeat(case:match("^activate (FFA.*)"), 100)
				local now = 100
				host.units[82].kind = "UNIT_CARAVEL"
				if case == "activate FFA no highlight" then host.highlights = {} end
				if case == "activate FFA two moves" then
					table.insert(rows, 2, {kind = "unit", subject = 82, verb = "MOVE_TO", x = 47, y = 29})
				end
				if case == "activate FFA watch" then
					cfg.OrderQueue, CivvisPace.on = true, true
					CivvisQueue.reset(100)
					CivvisPace.reset(-1)
					UI.GetElapsedTime = function() return now end
				end
				applyOrders(player, PID, 100, rows)
				if case == "activate FFA watch" then
					check(case .. " queues both orders", CivvisQueue.pendingCount(), 2)
					check(case .. " waits for the camera", #sent, 0)
					for _ = 1, 8 do
						now = now + 2
						CivvisQueue.drain(player, PID, 100)
						if #sent > 0 and sent[#sent] == "sail" then host.units[82].x = 48 end
					end
					check(case .. " drains", CivvisQueue.pendingCount(), 0)
				end
				restore()
			else
				applyOrders(player, PID, 182, rows)
			end
			UnitManager.RequestOperation, UnitManager.RequestCommand = beforeOp, beforeCommand
			return table.concat(sent, ",")
		end
		-- Series 5 Game 4, Indonesia, turns 92 and 96. Santa Cruz and
		-- the idle Galley were in different Harbors. The camera deferred
		-- his move, so the queue must still see any orders for the ship.
		local restore, now, frame = nil, 100, CivvisFrames.current
		local function tick(turn)
			now = now + 2
			CivvisQueue.drain(player, PID, turn)
		end
		if mode then
			restore = ffaSeat(mode, 144)
			cfg.OrderQueue = true
			CivvisQueue.reset(144)
			CivvisPace.reset(-1)
			CivvisPace.on = mode == "FFA watch"
			UI.GetElapsedTime = function() return now end
		end
		applyOrders(player, PID, 144, rows)
		if mode == "FFA watch" then
			check(case .. " waits for the camera", #admiralOrders(), 0)
			if case == "harbor camera frame" then CivvisFrames.current = frame + 1 end
			if case == "harbor camera handover" then Game.GetLocalPlayer = function() return PID + 1 end end
			tick(144)
			tick(144)
		end
		if case:match("^harbor arrival") then
			check(case .. " one walk before arrival", #admiralOrders(), 1)
			check(case .. " waits for arrival", CivvisQueue.pendingCount(), 1)
			tick(144)
			check(case .. " no transfer on old tile", checked, 0)
			u.x, u.y, u.moves = 52, 38, 1
			host.paths["81:" .. ship] = {plots = {braga}, turns = {0}}
			menu = {plots = {porto}}
			if case == "harbor arrival frame" then CivvisFrames.current = frame + 1
			elseif case == "harbor arrival over" then UI.HasSentTurnComplete = function() return true end
			elseif case == "harbor arrival handover" then Game.GetLocalPlayer = function() return PID + 1 end
			elseif case == "harbor arrival moved" then host.units[82].x = 48
			elseif case == "harbor arrival replacement" then
				host.units[83], host.units[82] = host.units[82], nil
				host.units[83].id = 83
			elseif case == "harbor arrival missing" then host.units[82] = nil
			elseif case == "harbor arrival hidden" then host.highlights = {}
			elseif case == "harbor arrival no menu" then menu = {}
			elseif case == "harbor arrival stale" then u.moves = 0
			elseif case == "harbor arrival closed" then CivvisSolo.open = function() return false end
			elseif case == "harbor arrival route" then host.paths["81:" .. ship] = {plots = {braga, ship}, turns = {0, 1}}
			elseif case == "harbor arrival refused" then UnitManager.CanStartOperation = function() return false end end
			local turn = case == "harbor arrival late" and 145 or 144
			tick(turn)
			if mode == "FFA watch" then tick(turn) end
			local accepted = case == "harbor arrival"
			check(case .. " requests", #admiralOrders(), accepted and 2 or 1)
			check(case .. " rechecks the offered city", checked, accepted and 1 or 0)
			if accepted then
				check(case .. " uses the port", admiralOrders()[2] and admiralOrders()[2].x, 50)
				check(case .. " checks landing", CivvisQueue.pendingCount(), 1)
				u.x, u.y, u.moves = 50, 29, 0
			end
			tick(turn)
			check(case .. " no more actions", #admiralOrders(), accepted and 2 or 1)
			check(case .. " drains", CivvisQueue.pendingCount(), 0)
		end
		if restore then
			CivvisFrames.current = frame
			restore()
			CivvisQueue.reset(-1)
		end
		return row
	end
	for _, case in ipairs({"embedded", "app", "second port"}) do
		local row = voyage(case)
		check(case .. " uses one checked transfer", checked, 1)
		local sent = {}
		for _, order in ipairs(host.ops) do if order.id == 81 then sent[#sent + 1] = order end end
		check(case .. " issues one order to Santa Cruz", #sent, 1)
		check(case .. " transfers to Porto", sent[1] and sent[1].operation, op)
		check(case .. " watches Porto", row.x, 50)
		check(case .. " keeps the ship as destination", row._civvis_move_want and row._civvis_move_want[1], 49)
		check(case .. " records the waypoint", (lastEvent("gp_transfer_requested") or ""):find('"x":50', 1, true) ~= nil, true)
	end
	for _, case in ipairs({"activate", "activate app", "activate first", "activate FFA", "activate FFA watch"}) do
		check(case .. " before the ship leaves", voyage(case), "activate,sail")
		check(case .. " moved ahead only when needed", lastEvent("gp_before_sailing") ~= nil, case ~= "activate first")
	end
	for _, case in ipairs({"activate unavailable", "activate other mode", "activate other class", "activate land unit",
			"activate cooldown", "activate stale", "activate linked", "activate follow up", "activate walk first",
			"activate formation", "activate attack", "activate FFA off", "activate FFA observer",
			"activate FFA human", "activate FFA handover", "activate FFA over", "activate FFA stale",
			"activate FFA other seat", "activate FFA fallback", "activate FFA prior turn",
			"activate FFA no highlight", "activate FFA two moves"}) do
		local sent = voyage(case)
		if case:match("^activate FFA") then
			check(case .. " leaves the move first", sent:match("^[^,]+"), "sail")
		end
		check(case .. " preserves original priority", lastEvent("gp_before_sailing"), nil)
	end
	for _, case in ipairs({"harbor", "harbor royal", "harbor cothon", "harbor other highlight"}) do
		local row = voyage(case)
		local sent = {}
		for _, order in ipairs(host.ops) do if order.id == 81 then sent[#sent + 1] = order end end
		check(case .. " walks only once", #sent, 1)
		check(case .. " uses plain movement", sent[1] and sent[1].operation, GameInfo.UnitOperations.UNITOPERATION_MOVE_TO.Hash)
		check(case .. " steps into Braga", sent[1] and sent[1].x, 52)
		check(case .. " watches Braga", row.x, 52)
		check(case .. " remembers ship", row._civvis_move_want and row._civvis_move_want[1], 49)
		check(case .. " makes no transfer yet", checked, 0)
	end
	for _, case in ipairs({"harbor arrival", "harbor arrival moved", "harbor arrival missing", "harbor arrival replacement",
			"harbor arrival hidden", "harbor arrival no menu", "harbor arrival stale", "harbor arrival closed",
			"harbor arrival route", "harbor arrival late", "harbor arrival refused"}) do voyage(case) end
	for _, mode in ipairs({"FFA", "FFA watch"}) do
		for _, case in ipairs({"harbor arrival", "harbor arrival moved", "harbor arrival no menu",
				"harbor arrival hidden", "harbor arrival handover", "harbor arrival route",
				"harbor arrival frame", "harbor arrival over"}) do
			voyage(case, mode)
		end
		for _, case in ipairs({"harbor ship leaving", "ship leaving", "harbor no path", "harbor no port",
				"harbor stays", "no ship", "fog", "hidden city", "FORM_CORPS"}) do
			local row = voyage(case, mode)
			check(mode .. " " .. case .. " keeps the order", row.x, 49)
			check(mode .. " " .. case .. " no transfer", checked, 0)
		end
	end
	for _, case in ipairs({"harbor camera frame", "harbor camera handover"}) do
		local row = voyage(case, "FFA watch")
		check(case .. " leaves the Admiral alone", #admiralOrders(), 0)
		check(case .. " keeps the ship as destination", row.x, 49)
	end
	for _, mode in ipairs({"FFA human", "FFA handover", "FFA observer", "FFA fallback", "FFA over",
			"FFA off", "FFA stale", "FFA prior turn", "FFA other seat"}) do
		local row = voyage("harbor", mode)
		check(mode .. " stays in the Harbor", row.x, 49)
		check(mode .. " leaves the Admiral alone", #admiralOrders(), 0)
	end
	for _, case in ipairs({"harbor queue off", "harbor commerce", "harbor no home", "harbor no port", "harbor wrong route",
			"harbor long route", "harbor stays", "harbor no path", "harbor ship leaving", "harbor no offer",
			"harbor unavailable", "harbor error", "other mode", "closed", "fog", "hidden city", "land", "no ship", "not highlighted",
			"already there", "linked", "civilian", "embarked", "other person", "empty", "rival city", "not adjacent",
			"FORM_CORPS", "FORM_ARMY", "ENTER_FORMATION", "nearby", "follow up", "ship leaving", "refused", "direct refused", "sailing"}) do
		local row = voyage(case)
		check(case .. " checks only the chosen transfer", checked, (case == "refused" or case == "direct refused") and 1 or 0)
		check(case .. " keeps the order", row.x, 49)
		check(case .. " no alternate transfer", lastEvent("gp_transfer_requested"), nil)
		for _, sent in ipairs(host.ops) do check(case .. " no teleport sent", sent.operation == op, false) end
	end
	plots[start], plots[plotIndex(52, 38)] = nil, nil
	plots[porto], plots[second] = nil, nil
	-- The Artist in single-20261225T012721Z-p2 t98 has zero action
	-- charges and an open slot at (52,17) in the city at (51,18).
	-- The recording has the refusal. The menu is a host fixture.
	local oldCities, oldSurvey = rawget(_G, "Cities"), CivvisGreatWorks.survey
	local district, centre = plotIndex(52, 17), plotIndex(51, 18)
	local creatorUnits = { ARTIST = "UNIT_GREAT_ARTIST", WRITER = "UNIT_GREAT_WRITER",
		MUSICIAN = "UNIT_GREAT_MUSICIAN" }
	local function creator(case, class)
		reset(83)
		LOG = {}
		class = class or "ARTIST"
		local kind = assert(creatorUnits[class])
		GameInfo.Units[kind] = { UnitType = kind, Combat = 0, RangedCombat = 0 }
		GameInfo.GreatPersonClasses[GP_CLASS] = { GreatPersonClassType = "GREAT_PERSON_CLASS_" .. class }
		GameInfo.GreatPersonIndividuals[GP_INDIVIDUAL] = { GreatPersonIndividualType = "TEST_" .. class }
		cfg.SoloSeat, cfg.SoloNamed, cfg.SoloEmbedded = case ~= "other mode", true, case ~= "app"
		CivvisSolo = { channel = { emit = function(_, _, line) LOG[#LOG + 1] = line end },
			seat = PID, person = function() return 1 end, open = function() return true end }
		PlayersVisibility = { [PID] = { IsVisible = function(_, x)
			return not (case == "fog" and x == 52 or case == "hidden city" and x == 51)
		end } }
		local u = host.units[83]
		u.kind, u.x, u.y = kind, 53, 21
		owner, checked = PID, false
		plots[district], plots[centre] = port(52, 17), port(51, 18)
		plots[district].IsCity = function() return false end
		if case == "lost city" then plots[centre].GetOwner = function() return 1 end end
		Map.GetPlot = function(x, y) return plots[plotIndex(x, y)] end
		Cities = { GetPlotPurchaseCity = function(p)
			if p == plots[district] and case ~= "unknown city" then return plots[centre] end
		end }
		CivvisGreatWorks.survey = function(_, _, fresh)
			if case == "unreadable" then return nil end
			local slots = { { plot = district, accepts = {
				GREATWORKOBJECT_PORTRAIT = true, GREATWORKOBJECT_MUSIC = true, GREATWORKOBJECT_WRITING = true } } }
			if fresh and case == "filled" then slots = {} end
			if case == "wrong work" then slots[1].accepts = { GREATWORKOBJECT_WRITING = true } end
			if case == "different district" then slots[1].plot = centre end
			if case == "nearer" or case == "fallback" then slots[2] = {plot = centre, accepts = slots[1].accepts} end
			return { slots = slots, district_plots = { [district] = true } }
		end
		UnitManager.CanStartOperation = function(_, operation, _, params)
			if operation ~= op then return true end
			checked = params.x == 51 and params.y == 18
			return checked and case ~= "refused"
		end
		host.charges, host.highlights, menu = 0, {district}, {plots = {centre}}
		local origin = plotIndex(u.x, u.y)
		local row = {kind = "unit", subject = 83, verb = "MOVE_TO", x = 52, y = 17}
		local rows = {row}
		local path = { plots = {origin}, turns = {0} }
		host.paths["83:" .. district] = path
		if case == "walk" or case == "nearer" then path.plots[2], path.turns[2] = district, 1 end
		if case == "nearer" or case == "fallback" then
			host.highlights[2] = centre
			menu.plots = {}
			host.paths["83:" .. centre] = { plots = {origin, centre}, turns = {0, 1} }
		end
		if case == "spent" then u.moves = 0
		elseif case == "linked" then u.formationCount = 2
		elseif case == "wrong menu" then menu.plots = {porto}
		elseif case == "no highlight" then host.highlights = {}
		elseif case == "foreign" then owner = 1
		elseif case == "follow up" then rows[2] = {kind = "unit", subject = 83, verb = "ACTIVATE_GREAT_PERSON"}
		elseif case == "city reserved" then rows[2] = {kind = "unit", subject = 84, verb = "MOVE_TO", x = 51, y = 18}
		elseif case == "district reserved" then rows[2] = {kind = "unit", subject = 84, verb = "MOVE_TO", x = 52, y = 17}
		elseif case == "linking" then rows[2] = {kind = "unit", subject = 84, verb = "ENTER_FORMATION", x = PID, y = 83}
		elseif case == "activating" then CivvisLedger.expected_gp_activation["83"] = 98
		elseif case == "close" then u.x, u.y = 53, 17 end
		applyOrders(player, PID, 98, rows)
		CivvisLedger.expected_gp_activation["83"] = nil
		GameInfo.Units[kind] = nil
		return row
	end
	for _, class in ipairs({"ARTIST", "WRITER", "MUSICIAN"}) do
		local row = creator(class == "WRITER" and "app" or "embedded", class)
		check(class .. " checks the offered city", checked, true)
		check(class .. " transfers once", #host.ops, 1)
		check(class .. " uses the transfer operation", host.ops[1] and host.ops[1].operation, op)
		check(class .. " watches the city", row.x, 51)
		check(class .. " keeps the activation plot", row._civvis_move_want and row._civvis_move_want[1], 52)
		check(class .. " names the transfer", lastEvent("gp_transfer_requested") ~= nil, true)
	end
	for _, case in ipairs({"fog", "hidden city", "other mode", "filled", "unreadable", "unknown city",
			"linking", "activating", "city reserved", "district reserved", "lost city", "wrong work", "different district",
			"refused", "wrong menu", "no highlight", "foreign", "linked", "spent", "follow up", "close"}) do
		local row = creator(case)
		check("creator " .. case .. " keeps the destination", row.x, 52)
		check("creator " .. case .. " does not transfer", lastEvent("gp_transfer_requested"), nil)
		for _, sent in ipairs(host.ops) do check("creator " .. case .. " no transfer", sent.operation == op, false) end
	end
	for _, case in ipairs({"walk", "nearer", "fallback"}) do
		creator(case)
		check(case .. " sends just one walk", #host.ops, 1)
		check(case .. " sends a walk", host.ops[1] and host.ops[1].operation, "UNITOPERATION_MOVE_TO")
		check(case .. " takes the nearer slot only after refusal", host.ops[1] and host.ops[1].x,
			case == "fallback" and 51 or 52)
	end
	rawset(_G, "Cities", oldCities)
	CivvisGreatWorks.survey = oldSurvey
	plots[district], plots[centre] = nil, nil
	GameInfo.Units.UNIT_CARAVEL = nil
	GameInfo.Units.UNIT_PORTUGUESE_NAU, GameInfo.Units.UNIT_MUSKETMAN, GameInfo.Units.UNIT_TRADER = nil, nil, nil
	cfg.SoloSeat, cfg.SoloNamed, cfg.SoloEmbedded = oldSeat, oldNamed, oldEmbedded
	rawset(_G, "CivvisSolo", oldSolo)
	rawset(_G, "ExposedMembers", oldShare)
	rawset(_G, "UI", oldUI)
	Map.GetAdjacentPlot, GameInfo.Districts = beforeAdjacent, beforeDistrict
	PlayersVisibility = oldVisibility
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
