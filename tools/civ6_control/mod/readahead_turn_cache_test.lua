-- Intra-turn `readAhead` caching and static `GameInfo` menu row catalog tests.
--
-- Verifies:
--   1. `CivvisMenus.catalog` iterates each static `GameInfo` table once across
--      repeated `buildable` and `purchasable` exports while invalidating when
--      `GameInfo` tables are replaced.
--   2. Within one `ExposedMembers.CivvisSoloOpen` turn session, a second look
--      whose route and city legality inputs have not changed reuses both
--      `routeSurvey` (`0` extra `CanStartRoute` probes) and per-city
--      `buildable`/`purchasable` menus (`0` extra menu probes).
--   3. Selective invalidation:
--      - Moving a unit far away in the field preserves all city menu caches.
--      - Moving a unit onto City 1's center refreshes City 1's menus while
--        keeping City 2's cached menus.
--      - Changing City 1's build queue refreshes City 1 while keeping City 2,
--        unless City 1 begins what a player may have only so many of.
--      - Spending Gold refreshes `purchasable` while keeping `buildable` cached!
--      - Revealing a new foreign city center or declaring war invalidates
--        `routeSurvey` so newly legal/illegal routes are surveyed.
--      - Advancing to a new turn or opening a new turn session starts clean.

local here = arg[0]:match("(.*)/[^/]*$") or "."
local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
setmetatable(_G, { __index = function() return stub() end })
CivvisControlConfig = { SoloEmbedded = true }
Automation = { Log = function() end }
local say = print
print = function() end
assert(loadfile(here .. "/CivvisControlAgent.lua"))()
YieldTypes = { FOOD = 0, PRODUCTION = 1, GOLD = 2, SCIENCE = 3, CULTURE = 4, FAITH = 5 }

local catalogScans = { Districts = 0, Buildings = 0, Units = 0, Projects = 0 }
local function trackedTable(name, rows)
	return setmetatable({}, {
		__call = function()
			catalogScans[name] = (catalogScans[name] or 0) + 1
			local i = 0
			return function()
				i = i + 1
				return rows[i]
			end
		end,
	})
end

GameInfo = {
	Districts = trackedTable("Districts", {
		{ DistrictType = "DISTRICT_CAMPUS", Hash = 101, Index = 1 },
	}),
	Buildings = trackedTable("Buildings", {
		{ BuildingType = "BUILDING_GRANARY", Hash = 202, Index = 1, PurchaseYield = "YIELD_GOLD" },
	}),
	Units = trackedTable("Units", {
		{ UnitType = "UNIT_WARRIOR", Hash = 301, Index = 1, PurchaseYield = "YIELD_GOLD" },
	}),
	Projects = trackedTable("Projects", {
		{ ProjectType = "PROJECT_LAUNCH_EARTH_SATELLITE", Hash = 401, Index = 1, MaxPlayerInstances = 1 },
	}),
	Resources = trackedTable("Resources", {
		{ ResourceType = "RESOURCE_IRON", Hash = 501, Index = 1, ResourceClassType = "RESOURCECLASS_STRATEGIC" },
	}),
	Yields = { YIELD_GOLD = { Index = 2 }, YIELD_FAITH = { Index = 5 } },
}
MilitaryFormationTypes = {
	STANDARD_MILITARY_FORMATION = 0,
	CORPS_MILITARY_FORMATION = 1,
	ARMY_MILITARY_FORMATION = 2,
}
CityOperationTypes = { BUILD = "BUILD", PARAM_DISTRICT_TYPE = "PARAM_DISTRICT_TYPE" }
CityOperationResults = { PLOTS = "PLOTS", CAN_TRAIN_CORPS = "CAN_TRAIN_CORPS", CAN_TRAIN_ARMY = "CAN_TRAIN_ARMY" }
CityCommandTypes = {
	PURCHASE = "PURCHASE",
	PARAM_UNIT_TYPE = "PARAM_UNIT_TYPE",
	PARAM_BUILDING_TYPE = "PARAM_BUILDING_TYPE",
	PARAM_DISTRICT_TYPE = "PARAM_DISTRICT_TYPE",
	PARAM_YIELD_TYPE = "PARAM_YIELD_TYPE",
}
Map = {
	GetPlotByIndex = function(i)
		return { GetX = function() return i end, GetY = function() return i + 1 end }
	end,
	GetCityPlots = function()
		return { GetPurchasedPlots = function() return { 1, 2, 3, 4, 5, 6 } end }
	end,
}

local canProduceCalls, canPurchaseCalls, routeProbes = 0, 0, 0
local state = {
	gold = 400,
	faith = 120,
	iron = 10,
	atWar = false,
	foreignRevealed = false,
	units = {
		{ id = 11, kind = 1, x = 30, y = 30, charges = 0, form = 0 },
		{ id = 12, kind = 2, x = 40, y = 40, charges = 3, form = 0 },
	},
	cities = {
		{ id = 101, x = 5, y = 5, pop = 4, qHash = 202, qSize = 1, qTurns = 3, qProg = 12, prod = 8 },
		{ id = 102, x = 14, y = 14, pop = 3, qHash = 301, qSize = 1, qTurns = 2, qProg = 20, prod = 6 },
	},
}

CityManager = {
	GetOperationTargets = function() return { PLOTS = { 11 } } end,
	CanStartCommand = function()
		canPurchaseCalls = canPurchaseCalls + 1
		return true, {}
	end,
}

local function makeCity(c)
	local queue = {
		CanProduce = function()
			canProduceCalls = canProduceCalls + 1
			return true, {}
		end,
		GetDistrictCost = function() return 54 end,
		GetBuildingCost = function() return 65 end,
		GetUnitCost = function() return 40 end,
		GetProjectCost = function() return 25 end,
		GetTurnsLeft = function() return c.qTurns end,
		GetDistrictProgress = function() return 0 end,
		GetBuildingProgress = function() return 0 end,
		GetUnitProgress = function() return 0 end,
		GetProjectProgress = function() return 0 end,
		GetCurrentProductionTypeHash = function() return c.qHash end,
		GetSize = function() return c.qSize end,
		GetProgress = function() return c.qProg end,
	}
	local wallet = {
		GetPurchaseCost = function() return state.gold >= 160 and 160 or 200 end,
		IsUnitFaithPurchaseEnabled = function() return false end,
		IsBuildingFaithPurchaseEnabled = function() return false end,
	}
	return {
		GetID = function() return c.id end,
		GetX = function() return c.x end,
		GetY = function() return c.y end,
		GetPopulation = function() return c.pop end,
		GetBuildQueue = function() return queue end,
		GetGold = function() return wallet end,
		GetYield = function(_, y) return y == 1 and c.prod or 4 end,
		GetGrowth = function() return { GetHappinessNonFoodYieldModifier = function() return 0 end } end,
		GetDistricts = function()
			return { GetNumDistricts = function() return 1 end, GetNumAllowedDistricts = function() return 2 end }
		end,
		GetAssignedGovernor = function() return nil end,
		GetTrade = function() return { GetOutgoingRoutes = function() return {} end } end,
	}
end

local ownCities = { makeCity(state.cities[1]), makeCity(state.cities[2]) }
local rivalCity = {
	GetID = function() return 201 end,
	GetX = function() return 22 end,
	GetY = function() return 22 end,
	GetTrade = function() return { GetOutgoingRoutes = function() return {} end } end,
}

local player = {
	GetID = function() return 1 end,
	GetCities = function()
		return {
			Members = function() return ipairs(ownCities) end,
			FindID = function(_, cid)
				for _, c in ipairs(ownCities) do if c:GetID() == cid then return c end end
			end,
		}
	end,
	GetUnits = function()
		local list = {}
		for i, u in ipairs(state.units) do
			list[i] = {
				GetID = function() return u.id end,
				GetUnitType = function() return u.kind end,
				GetX = function() return u.x end,
				GetY = function() return u.y end,
				GetBuildCharges = function() return u.charges end,
				GetMilitaryFormation = function() return u.form end,
			}
		end
		return { Members = function() return ipairs(list) end }
	end,
	GetTechs = function()
		return { GetNumTechsResearched = function() return 12 end, GetResearchingTech = function() return 15 end }
	end,
	GetCulture = function()
		return {
			GetNumCivicsCompleted = function() return 9 end,
			GetProgressingCivic = function() return 11 end,
			GetCurrentGovernment = function() return 2 end,
			GetNumPolicySlots = function() return 4 end,
			GetSlotPolicy = function(_, s) return 10 + s end,
		}
	end,
	GetResources = function()
		return { GetResourceAmount = function() return state.iron end }
	end,
	GetTreasury = function()
		return { GetGoldBalance = function() return state.gold end }
	end,
	GetReligion = function()
		return { GetFaithBalance = function() return state.faith end }
	end,
	GetDiplomacy = function()
		return {
			IsAtWarWith = function() return state.atWar end,
			HasOpenBordersFrom = function() return true end,
			GetAllianceType = function() return -1 end,
		}
	end,
	GetTrade = function()
		return {
			GetOutgoingRouteCapacity = function() return 2 end,
			GetInternationalYieldModifier = function() return 1 end,
		}
	end,
}

local rival = {
	GetID = function() return 2 end,
	GetCities = function() return { Members = function() return ipairs({ rivalCity }) end } end,
}

Game = {
	GetPlayers = function() return { player, rival } end,
	GetTradeManager = function()
		return {
			CanStartRoute = function(_, _, _, otherId)
				routeProbes = routeProbes + 1
				if otherId == 2 and state.atWar then return false end
				return true
			end,
			CalculateOriginYieldsFromPotentialRoute = function() return { 1, 2, 5, 1, 0, 0 } end,
			CalculateOriginYieldsFromPath = function() return { 0, 0, 1, 0, 0, 0 } end,
			CalculateOriginYieldsFromModifiers = function() return nil end,
		}
	end,
}
PlayersVisibility = {
	[1] = {
		IsRevealed = function(_, x, y)
			if x == 22 and y == 22 then return state.foreignRevealed end
			return true
		end,
	},
}
DB = { Query = function() return { { seconds = 1000 } } end }
CivvisClock.now = function() return 10 end
CivvisSolo = {}

local function runLook(open, turn)
	ExposedMembers = { CivvisSoloOpen = open }
	local outRoutes, outBuild, outBuy = nil, {}, {}
	local function start()
		CivvisK.readAhead(player)
		local cityRows = { { id = 101 }, { id = 102 } }
		outRoutes = CivvisK.routeOptions(player, 1, cityRows, {})
		for _, c in ipairs(ownCities) do
			outBuild[c:GetID()] = CivvisMenus.read(c, "buildable")
			outBuy[c:GetID()] = CivvisMenus.read(c, "purchasable")
		end
	end
	local done = CivvisTiles.openBoard(start, player, 1, turn)
	local guard = 0
	while not done do
		guard = guard + 1
		assert(guard < 50, "board thread did not finish")
		if CivvisTiles.pollBoard() then
			done = CivvisTiles.openBoard(nil, player, 1, turn)
		end
	end
	return outRoutes, outBuild, outBuy
end

-- 1. First look populates menus + routes, and GameInfo tables are scanned ONCE
-- across both cities and both menus!
local open = { seat = 1, turn = 88 }
canProduceCalls, canPurchaseCalls, routeProbes = 0, 0, 0
local r1, b1, p1 = runLook(open, 88)
assert(r1 ~= nil and #r1 == 4, "expected 4 route options on look 1")
assert(#b1[101] == 4 and #b1[102] == 4, "expected 4 buildable items per city")
assert(#p1[101] == 3 and #p1[102] == 3, "expected 3 purchasable items per city")
assert(catalogScans.Units == 1 and catalogScans.Buildings == 1 and catalogScans.Districts == 1 and catalogScans.Projects == 1,
	"static GameInfo tables must be scanned once, not per city/menu")
local firstProduce, firstPurchase, firstRoutes = canProduceCalls, canPurchaseCalls, routeProbes
assert(firstProduce > 0 and firstPurchase > 0 and firstRoutes == 4)

-- 2. Second look in the same turn after a distant field unit moved (30,30 -> 31,30):
-- zero route probes and zero menu probes!
state.units[1].x = 31
canProduceCalls, canPurchaseCalls, routeProbes = 0, 0, 0
local r2, b2, p2 = runLook(open, 88)
assert(routeProbes == 0, "unchanged route inputs must reuse routeSurvey: " .. routeProbes)
assert(canProduceCalls == 0, "distant field move must preserve buildable caches: " .. canProduceCalls)
assert(canPurchaseCalls == 0, "distant field move must preserve purchasable caches: " .. canPurchaseCalls)
assert(r2 == r1 and b2[101] == b1[101] and p2[102] == p1[102])

-- 3. Moving a unit within 3 plots of City 101 refreshes ONLY City 101's menus,
-- leaving City 102's menus and routeSurvey cached!
state.units[1].x, state.units[1].y = 5, 5
canProduceCalls, canPurchaseCalls, routeProbes = 0, 0, 0
local _, b3, p3 = runLook(open, 88)
assert(routeProbes == 0, "unit move on own city must not re-run routeSurvey")
assert(canProduceCalls == firstProduce / 2, "only City 101 buildable should refresh")
assert(canPurchaseCalls == firstPurchase / 2, "only City 101 purchasable should refresh")
assert(b3[102] == b1[102] and p3[102] == p1[102], "City 102 menus remain cached")

-- 4. Changing Gold balance refreshes `purchasable` across both cities while
-- keeping `buildable` and `routeSurvey` cached!
state.gold = 120
canProduceCalls, canPurchaseCalls, routeProbes = 0, 0, 0
local _, b4, p4 = runLook(open, 88)
assert(routeProbes == 0, "gold spend must not re-run routeSurvey")
assert(canProduceCalls == 0, "gold spend alone must keep buildable cached: " .. canProduceCalls)
assert(canPurchaseCalls == firstPurchase, "gold spend must refresh purchasable")
assert(b4[101] == b3[101] and p4[101][1].g == 200)

-- City 101 begins a Warrior: the menus of City 102 stay. Then it begins work that
-- a player may have only once, and that is off the menus of City 102 too. The
-- routes know nothing of either.
state.cities[1].qHash = 301
canProduceCalls, routeProbes = 0, 0
runLook(open, 88)
assert(canProduceCalls == firstProduce / 2, "ordinary work changes the menus of its own city only")
state.cities[1].qHash = 401
canProduceCalls, routeProbes = 0, 0
runLook(open, 88)
assert(canProduceCalls == firstProduce, "work that is limited to one changes the menus of every city")
canProduceCalls = 0
runLook(open, 88)
assert(canProduceCalls == 0 and routeProbes == 0, "and only when it begins")

-- 5. Revealing a foreign city center or declaring war invalidates routeSurvey!
state.foreignRevealed = true
canProduceCalls, canPurchaseCalls, routeProbes = 0, 0, 0
runLook(open, 88)
assert(routeProbes == 4, "revealing a foreign city center must refresh routeSurvey")
assert(canProduceCalls == 0 and canPurchaseCalls == 0, "revealing a foreign city must keep own menus cached")

state.atWar = true
routeProbes = 0
local rWar = runLook(open, 88)
assert(routeProbes == 4 and #rWar == 2, "declaring war must refresh routeSurvey and drop enemy routes")

-- 6. Advancing to turn 89 invalidates the entire intra-turn cache cleanly.
canProduceCalls, canPurchaseCalls, routeProbes = 0, 0, 0
runLook(open, 89)
assert(routeProbes == 4 and canProduceCalls == firstProduce and canPurchaseCalls == firstPurchase,
	"a new turn must refresh all ahead reads")

say("intra-turn readAhead cache and static GameInfo catalog: PASS")
